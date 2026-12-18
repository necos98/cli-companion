//! Gli account che GitHub CLI conosce in un ambiente (Windows o una distro WSL): solo i login, mai i
//! token. `gh` assente, vecchio (senza `--json`) o non autenticato vale "nessun account".

use super::gh::GhRunner;
use super::identity::{is_login, without_output};
use crate::platform::Target;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Per quanto valgono gli account letti: meno dell'intervallo con cui l'interfaccia rilegge gli utenti,
/// cosi' ogni giro di lettura li chiede una volta sola ma li trova aggiornati.
const ACCOUNTS_TTL: Duration = Duration::from_secs(5 * 60);
/// Senza `--show-token`, che aggiungerebbe i token alla risposta.
const AUTH_STATUS: [&str; 4] = ["auth", "status", "--json", "hosts"];

/// Di ogni account si legge solo il login: gli altri campi si ignorano.
#[derive(Deserialize)]
struct AuthStatus {
    #[serde(default)]
    hosts: HashMap<String, Vec<HostAccount>>,
}

#[derive(Deserialize)]
struct HostAccount {
    #[serde(default)]
    login: String,
}

/// I login noti a `gh`, su qualunque host. Non fallisce: senza risposta non ce ne sono.
fn known_logins(gh: &dyn GhRunner) -> Vec<String> {
    match gh.run(&AUTH_STATUS) {
        // Un account scaduto puo' far uscire `gh` con errore: conta cio' che ha risposto.
        Ok(out) => parse_logins(&out.stdout),
        Err(e) => {
            log::info!("account di GitHub CLI non letti: {}", without_output(&e));
            Vec::new()
        }
    }
}

fn parse_logins(json: &str) -> Vec<String> {
    let Ok(status) = serde_json::from_str::<AuthStatus>(json) else { return Vec::new() };
    let mut logins: Vec<String> =
        status.hosts.into_values().flatten().map(|a| a.login).filter(|l| is_login(l)).collect();
    logins.sort();
    logins.dedup();
    logins
}

/// Login letti dal primo che li chiede: gli altri aspettano lo stesso risultato.
type SharedLogins = Arc<OnceLock<Arc<[String]>>>;

struct Entry {
    created: Instant,
    logins: SharedLogins,
}

/// Account per ambiente, con scadenza.
pub(super) struct GhAccounts {
    ttl: Duration,
    entries: Mutex<HashMap<Target, Entry>>,
}

impl GhAccounts {
    pub(super) fn new(ttl: Duration) -> Self {
        Self { ttl, entries: Mutex::new(HashMap::new()) }
    }

    /// Quelli dell'app.
    pub(super) fn shared() -> &'static Self {
        static SHARED: OnceLock<GhAccounts> = OnceLock::new();
        SHARED.get_or_init(|| GhAccounts::new(ACCOUNTS_TTL))
    }

    /// I login dell'ambiente `target`: `gh` parte una volta sola anche con richieste contemporanee.
    pub(super) fn logins(&self, target: &Target, gh: &dyn GhRunner) -> Arc<[String]> {
        // La lettura avviene fuori dal lock della mappa: gli altri ambienti non aspettano.
        self.entry(target).get_or_init(|| known_logins(gh).into()).clone()
    }

    fn entry(&self, target: &Target) -> SharedLogins {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = entries.get(target).filter(|e| e.created.elapsed() < self.ttl) {
            return entry.logins.clone();
        }
        let logins = SharedLogins::default();
        entries.insert(target.clone(), Entry { created: Instant::now(), logins: logins.clone() });
        logins
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::GitOut;
    use crate::git::testing::{gh_hosts, FakeGh};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Barrier;

    const LONG_TTL: Duration = Duration::from_secs(3600);

    fn wsl(distro: &str) -> Target {
        Target::Wsl { distro: distro.to_string() }
    }

    #[test]
    fn reads_the_logins_of_every_host_without_asking_for_tokens() {
        let gh = FakeGh::stdout(
            r#"{"hosts":{
                "github.com":[
                    {"state":"success","active":true,"host":"github.com","login":"octo-home","scopes":"repo"},
                    {"state":"error","active":false,"host":"github.com","login":"octo-work","error":"expired"}],
                "git.example.com":[{"login":"octo-home"},{"login":""},{"login":"not a login"},{}]}}"#,
        );
        assert_eq!(known_logins(&gh), ["octo-home", "octo-work"]);
        assert_eq!(*gh.calls.borrow(), [["auth", "status", "--json", "hosts"]]);
    }

    #[test]
    fn a_reply_with_an_error_exit_still_counts() {
        let stdout = gh_hosts(&["octo"]);
        let gh = FakeGh::replying(Ok(GitOut { ok: false, stdout, stderr: "token expired".into(), truncated: false }));
        assert_eq!(known_logins(&gh), ["octo"]);
    }

    #[test]
    fn gh_missing_old_or_logged_out_means_no_accounts() {
        for gh in [
            FakeGh::replying(Err("gh auth status: program not found (os error 2)".into())),
            FakeGh::failing("env: 'gh': No such file or directory"),
            FakeGh::failing("unknown flag: --json"),
            FakeGh::failing("You are not logged into any GitHub hosts. To log in, run: gh auth login"),
            FakeGh::stdout(r#"{"hosts":{}}"#),
            FakeGh::stdout("{}"),
            FakeGh::stdout("<html>"),
        ] {
            assert!(known_logins(&gh).is_empty(), "{:?}", gh.reply);
        }
    }

    #[test]
    fn each_environment_is_read_once_and_has_its_own_accounts() {
        let accounts = GhAccounts::new(LONG_TTL);
        let (windows, ubuntu) = (FakeGh::stdout(&gh_hosts(&["octo-win"])), FakeGh::stdout(&gh_hosts(&["octo-wsl"])));
        for _ in 0..3 {
            assert_eq!(*accounts.logins(&Target::Windows, &windows), ["octo-win"]);
            assert_eq!(*accounts.logins(&wsl("Ubuntu"), &ubuntu), ["octo-wsl"]);
        }
        assert_eq!((windows.calls.borrow().len(), ubuntu.calls.borrow().len()), (1, 1));
        let debian = FakeGh::failing("env: 'gh': No such file or directory");
        assert!(accounts.logins(&wsl("Debian"), &debian).is_empty());
        assert!(accounts.logins(&wsl("Debian"), &debian).is_empty());
        assert_eq!(debian.calls.borrow().len(), 1, "anche l'assenza di gh si ricorda");
    }

    #[test]
    fn expired_accounts_are_read_again() {
        let accounts = GhAccounts::new(Duration::ZERO);
        let gh = FakeGh::stdout(&gh_hosts(&["octo"]));
        accounts.logins(&Target::Windows, &gh);
        accounts.logins(&Target::Windows, &gh);
        assert_eq!(gh.calls.borrow().len(), 2);
    }

    #[test]
    fn concurrent_requests_share_one_process() {
        struct CountingGh<'a>(&'a AtomicU32);
        impl GhRunner for CountingGh<'_> {
            fn run(&self, _args: &[&str]) -> Result<GitOut, String> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(GitOut { ok: true, stdout: gh_hosts(&["octo"]), stderr: String::new(), truncated: false })
            }

            fn dir_exists(&self) -> bool {
                true
            }
        }
        const REQUESTS: usize = 8;
        let (accounts, started, together) = (GhAccounts::new(LONG_TTL), AtomicU32::new(0), Barrier::new(REQUESTS));
        std::thread::scope(|scope| {
            for _ in 0..REQUESTS {
                scope.spawn(|| {
                    together.wait();
                    assert_eq!(*accounts.logins(&Target::Windows, &CountingGh(&started)), ["octo"]);
                });
            }
        });
        assert_eq!(started.load(Ordering::SeqCst), 1);
    }
}
