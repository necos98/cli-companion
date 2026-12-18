//! Cache in memoria dell'elenco delle pull request: `gh` chiama la rete, e
//! l'elenco serve anche al conteggio "N PR" di ogni workspace nella sidebar.

use super::dto::{GitPullRequestFilter, GitPullRequestsResult};
use crate::ttl_cache::TtlCache;
use std::sync::OnceLock;
use std::time::Duration;

/// Per quanto un elenco resta valido senza richiesta di aggiornamento.
const PR_CACHE_TTL: Duration = Duration::from_secs(60);

/// Workspace, repository (`"."` = root) e stato richiesto.
pub(super) type PrCacheKey = (String, String, GitPullRequestFilter);
pub(super) type PrCache = TtlCache<PrCacheKey, GitPullRequestsResult>;

pub(super) fn shared_cache() -> &'static PrCache {
    static CACHE: OnceLock<PrCache> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(PR_CACHE_TTL))
}

/// Dimentica gli elenchi di un repository: il suo `origin` o il suo account sono cambiati.
pub(super) fn forget_repository(cache: &PrCache, workspace_id: &str, repo: &str) {
    use GitPullRequestFilter::{All, Closed, Merged, Open};
    for state in [Open, Merged, Closed, All] {
        cache.remove(&(workspace_id.to_string(), repo.to_string(), state));
    }
}

/// L'elenco in cache per `key`, o quello letto da `fetch`. Con `refresh` si
/// rilegge sempre. Gli errori non si memorizzano: la richiesta dopo riprova.
pub(super) fn cached_or_fetch(
    cache: &PrCache,
    key: PrCacheKey,
    refresh: bool,
    fetch: impl FnOnce() -> Result<GitPullRequestsResult, String>,
) -> Result<GitPullRequestsResult, String> {
    if !refresh {
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
    }
    let fresh = fetch()?;
    cache.put(key, fresh.clone());
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn key(state: GitPullRequestFilter) -> PrCacheKey {
        ("ws".to_string(), ".".to_string(), state)
    }

    fn cache(ttl: Duration) -> PrCache {
        TtlCache::new(ttl)
    }

    fn counting<'a>(
        calls: &'a Cell<u32>,
        result: Result<GitPullRequestsResult, String>,
    ) -> impl FnOnce() -> Result<GitPullRequestsResult, String> + 'a {
        move || {
            calls.set(calls.get() + 1);
            result
        }
    }

    #[test]
    fn a_second_request_within_the_ttl_is_served_from_the_cache() {
        let (cache, calls) = (cache(Duration::from_secs(60)), Cell::new(0));
        let k = key(GitPullRequestFilter::Open);
        let first = cached_or_fetch(&cache, k.clone(), false, counting(&calls, Ok(GitPullRequestsResult::GhMissing)));
        let second = cached_or_fetch(&cache, k, false, counting(&calls, Ok(GitPullRequestsResult::NoGithubRemote)));
        assert_eq!(first.unwrap(), GitPullRequestsResult::GhMissing);
        assert_eq!(second.unwrap(), GitPullRequestsResult::GhMissing);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn refresh_rereads_and_replaces_the_cached_value() {
        let (cache, calls) = (cache(Duration::from_secs(60)), Cell::new(0));
        let k = key(GitPullRequestFilter::Open);
        cached_or_fetch(&cache, k.clone(), false, counting(&calls, Ok(GitPullRequestsResult::GhMissing))).unwrap();
        let forced =
            cached_or_fetch(&cache, k.clone(), true, counting(&calls, Ok(GitPullRequestsResult::NoGithubRemote)));
        assert_eq!(forced.unwrap(), GitPullRequestsResult::NoGithubRemote);
        assert_eq!(calls.get(), 2);
        let after = cached_or_fetch(&cache, k, false, counting(&calls, Ok(GitPullRequestsResult::GhMissing)));
        assert_eq!(after.unwrap(), GitPullRequestsResult::NoGithubRemote);
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn an_expired_entry_is_read_again() {
        let (cache, calls) = (cache(Duration::ZERO), Cell::new(0));
        let k = key(GitPullRequestFilter::Open);
        cached_or_fetch(&cache, k.clone(), false, counting(&calls, Ok(GitPullRequestsResult::GhMissing))).unwrap();
        cached_or_fetch(&cache, k, false, counting(&calls, Ok(GitPullRequestsResult::GhMissing))).unwrap();
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn each_state_and_workspace_has_its_own_entry() {
        let (cache, calls) = (cache(Duration::from_secs(60)), Cell::new(0));
        let result = || Ok(GitPullRequestsResult::GhMissing);
        cached_or_fetch(&cache, key(GitPullRequestFilter::Open), false, counting(&calls, result())).unwrap();
        cached_or_fetch(&cache, key(GitPullRequestFilter::All), false, counting(&calls, result())).unwrap();
        let other_ws = ("other".to_string(), ".".to_string(), GitPullRequestFilter::Open);
        cached_or_fetch(&cache, other_ws, false, counting(&calls, result())).unwrap();
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn forgetting_a_repository_rereads_its_lists_and_keeps_the_others() {
        let cache = cache(Duration::from_secs(60));
        let other = ("ws".to_string(), "api".to_string(), GitPullRequestFilter::Open);
        let all = [key(GitPullRequestFilter::Open), key(GitPullRequestFilter::Merged), other.clone()];
        for k in all.clone() {
            cache.put(k, GitPullRequestsResult::NoGithubRemote);
        }
        forget_repository(&cache, "ws", ".");
        assert_eq!(all.map(|k| cache.get(&k).is_some()), [false, false, true]);
    }

    #[test]
    fn errors_are_not_cached() {
        let (cache, calls) = (cache(Duration::from_secs(60)), Cell::new(0));
        let k = key(GitPullRequestFilter::Open);
        assert!(cached_or_fetch(&cache, k.clone(), false, counting(&calls, Err("boom".into()))).is_err());
        let retry = cached_or_fetch(&cache, k, false, counting(&calls, Ok(GitPullRequestsResult::GhMissing)));
        assert_eq!(retry.unwrap(), GitPullRequestsResult::GhMissing);
        assert_eq!(calls.get(), 2);
    }
}
