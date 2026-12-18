//! Le letture da GitHub: account, repository, proprietari, account proposto.

use super::support::*;
use crate::automation::GitOut;
use crate::git::link::address::{GithubRepo, RemoteAddress};
use crate::git::link::dto::{GhAccount, GhAccountList};
use crate::git::link::github::{accounts, check_address, owners, repositories, suggest_account};
use crate::git::temp_repo::TempRepo;

fn new_env() -> TestEnv {
    TestEnv::new(&TempRepo::folder("github-reads"))
}

fn account(login: &str, active: bool) -> GhAccount {
    GhAccount { login: login.into(), active }
}

#[test]
fn the_accounts_of_github_are_listed_from_the_active_one() {
    let env = new_env();
    let hosts = r#"{"hosts":{
        "git.example.com":[{"login":"altrove","active":true}],
        "github.com":[{"login":"octo-a"},{"login":"octo-work","active":true},{"login":"--x"},{"login":"app[bot]"}]}}"#;
    // Senza rete `gh` esce con errore ma elenca lo stesso gli account.
    env.reply("auth status", Ok(GitOut { ok: false, ..done(hosts) }));
    let expected = vec![account("octo-work", true), account("octo-a", false)];
    assert_eq!(accounts(&env).unwrap(), GhAccountList::Ok { accounts: expected });
}

#[test]
fn a_gh_that_cannot_help_is_an_answer_and_not_an_error() {
    for (reply, expected) in [
        (Err("gh auth status: program not found (os error 2)".into()), GhAccountList::GhMissing),
        (Ok(failed("env: 'gh': No such file or directory")), GhAccountList::GhMissing),
        (Ok(failed("unknown flag: --json")), GhAccountList::GhOutdated),
        (Ok(failed("You are not logged into any GitHub hosts.")), GhAccountList::GhNotAuthenticated),
        (Ok(done(r#"{"hosts":{}}"#)), GhAccountList::GhNotAuthenticated),
    ] {
        let env = new_env();
        env.reply("auth status", reply);
        assert_eq!(accounts(&env).unwrap(), expected);
    }
}

fn page_of(count: usize) -> Result<GitOut, String> {
    let repo = r#"{"full_name":"octo/app","private":true,"archived":false,"can_push":true}"#;
    Ok(done(&format!("[{}]", vec![repo; count].join(","))))
}

#[test]
fn repositories_are_read_page_by_page() {
    let env = new_env();
    env.reply("user/repos?per_page=100&page=1&", page_of(100));
    env.reply("user/repos?per_page=100&page=2&", page_of(3));
    let found = repositories(&env, "octo").unwrap();
    assert_eq!((found.repositories.len(), found.truncated), (103, false));
    assert_eq!(found.repositories[0].address, APP_URL);
}

#[test]
fn a_very_long_list_of_repositories_is_cut_and_says_so() {
    let env = new_env();
    env.reply("user/repos", page_of(100));
    let found = repositories(&env, "octo").unwrap();
    assert!(found.truncated);
    assert_eq!((found.repositories.len(), env.gh_calls.borrow().len()), (500, 5));
}

#[test]
fn archived_repositories_are_left_out() {
    let env = new_env();
    let list = r#"[{"full_name":"octo/old","private":false,"archived":true,"can_push":true},
                   {"full_name":"acme/app","private":false,"archived":false,"can_push":false}]"#;
    env.reply("user/repos", Ok(done(list)));
    let found = repositories(&env, "octo").unwrap().repositories;
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].full_name.as_str(), found[0].private, found[0].can_push), ("acme/app", false, false));
}

#[test]
fn the_owners_are_the_account_and_its_organizations() {
    let env = new_env();
    env.reply("user/orgs", Ok(done(r#"["zeta","Acme"]"#)));
    assert_eq!(owners(&env, "octo").unwrap(), ["octo", "Acme", "zeta"]);
}

#[test]
fn the_suggested_account_is_the_owner_or_the_one_that_can_push() {
    let accounts = [account("octo-home", true), account("octo-read", false), account("octo-work", false)];
    let suggest =
        |env: &TestEnv, owner: &str| suggest_account(env, &accounts, &GithubRepo::parse(owner, "app").unwrap());
    let env = new_env();
    assert_eq!(suggest(&env, "Octo-Work").unwrap().as_deref(), Some("octo-work"));
    assert!(env.gh_calls.borrow().is_empty(), "il proprietario basta");

    let shared = Hosted { private: true, access: vec![("octo-read", false), ("octo-work", true)] };
    env.hosted.borrow_mut().insert("acme/app".into(), shared);
    assert_eq!(suggest(&env, "acme").unwrap().as_deref(), Some("octo-work"));
    env.hosted.borrow_mut().get_mut("acme/app").unwrap().access.pop();
    assert_eq!(suggest(&env, "acme").unwrap().as_deref(), Some("octo-read"));
    assert_eq!(suggest(&env, "sconosciuto").unwrap(), None);

    env.reply("repos/", Ok(failed("error connecting to api.github.com")));
    assert!(suggest(&env, "acme").unwrap_err().contains("controlla la rete"));
}

#[test]
fn an_address_is_usable_even_when_no_account_can_be_suggested() {
    let check = |env: &TestEnv, url: &str| check_address(env, &RemoteAddress::parse(url).unwrap());
    let hosts = r#"{"hosts":{"github.com":[{"login":"octo","active":true}]}}"#;
    let env = new_env();
    env.reply("auth status", Ok(done(hosts)));
    assert_eq!(check(&env, APP_URL).account.as_deref(), Some("octo"));
    let hidden = check(&env, "https://github.com/acme/app.git");
    assert_eq!(hidden.account, None);
    assert!(hidden.account_problem.unwrap().contains("acme/app"));
    env.reply("repos/", Ok(failed("error connecting to api.github.com")));
    let offline = check(&env, "git@github.com:acme/app.git");
    assert!(offline.account_problem.unwrap().contains("controlla la rete"));

    let env = new_env();
    let elsewhere = check(&env, "https://gitlab.com/acme/app.git");
    assert_eq!((elsewhere.account, elsewhere.account_problem), (None, None));
    assert!(env.gh_calls.borrow().is_empty());
    env.reply("auth status", Err("gh: program not found (os error 2)".into()));
    assert_eq!(check(&env, APP_URL).account_problem, None, "di gh che manca parla l'elenco degli account");
}
