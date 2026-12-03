//! Storia dei commit (`git log`) con un formato a separatori sicuri: `%x1f`
//! tra i campi e `%x1e` a fine record, caratteri di controllo che non
//! compaiono in nomi, email e oggetti.

use super::dto::{GitCommit, GitLogFilter, GitRef, GitRefKind};
use super::input;
use super::runner::{list_cap, run_ok, GitRunner};

pub(super) const FIELD_SEP: char = '\u{1f}';
pub(super) const RECORD_SEP: char = '\u{1e}';
const MILLIS_PER_SECOND: i64 = 1000;
const SHORT_HASH_LEN: usize = 7;
const HEAD_ARROW: &str = "HEAD -> ";
const TAG_PREFIX: &str = "tag: ";
const BRANCH_PREFIX: &str = "refs/heads/";
const REMOTE_PREFIX: &str = "refs/remotes/";
const REMOTE_HEAD_SUFFIX: &str = "/HEAD";
const DETACHED_HEAD: &str = "HEAD";
const TAG_REF_PREFIX: &str = "refs/tags/";

/// Campi di un commit per `--format=` (senza terminatore: lo aggiunge il chiamante),
/// nell'ordine in cui li legge `parse_commit`.
pub(super) const COMMIT_FIELDS_FORMAT: &str = "%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s";
/// Numero di campi di `COMMIT_FIELDS_FORMAT`.
pub(super) const COMMIT_FIELD_COUNT: usize = 7;

/// Un commit dai suoi campi; `None` se mancano o l'ora non e' un numero.
pub(super) fn parse_commit(fields: &[&str]) -> Option<GitCommit> {
    let [hash, parents, author_name, author_email, date, refs, subject] = *fields.get(..COMMIT_FIELD_COUNT)? else {
        return None;
    };
    Some(GitCommit {
        hash: hash.to_string(),
        short: hash.chars().take(SHORT_HASH_LEN).collect(),
        parents: parents.split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect(),
        author_name: author_name.to_string(),
        author_email: author_email.to_string(),
        date: date.parse::<i64>().ok()?.saturating_mul(MILLIS_PER_SECOND),
        subject: subject.to_string(),
        refs: parse_refs(refs),
    })
}

/// Decorazioni di `%D` con `--decorate=full`: `HEAD -> refs/heads/main, tag: refs/tags/v1, refs/remotes/origin/main`.
/// Note, stash e `origin/HEAD` non sono utili alla storia e si scartano.
pub(super) fn parse_refs(decorations: &str) -> Vec<GitRef> {
    decorations.split(", ").filter_map(parse_ref).collect()
}

fn parse_ref(item: &str) -> Option<GitRef> {
    let item = item.trim();
    let (item, is_head) = match item.strip_prefix(HEAD_ARROW) {
        Some(rest) => (rest, true),
        None => (item, false),
    };
    let named = |name: &str, kind| Some(GitRef { name: name.to_string(), kind, is_head });
    if item == DETACHED_HEAD {
        return Some(GitRef { name: DETACHED_HEAD.to_string(), kind: GitRefKind::Head, is_head: true });
    }
    if let Some(tag) = item.strip_prefix(TAG_PREFIX) {
        return named(tag.strip_prefix(TAG_REF_PREFIX).unwrap_or(tag), GitRefKind::Tag);
    }
    if let Some(branch) = item.strip_prefix(BRANCH_PREFIX) {
        return named(branch, GitRefKind::Branch);
    }
    let remote = item.strip_prefix(REMOTE_PREFIX)?;
    if remote.ends_with(REMOTE_HEAD_SUFFIX) {
        return None;
    }
    named(remote, GitRefKind::Remote)
}

/// Record completi dell'output (l'ultimo, se l'output e' stato troncato, e' incompleto e si scarta).
fn complete_records(out: &str) -> impl Iterator<Item = &str> {
    let mut records: Vec<&str> = out.split(RECORD_SEP).collect();
    records.pop();
    records.into_iter().map(|r| r.trim_start_matches('\n')).filter(|r| !r.is_empty())
}

pub(super) fn parse_log(out: &str) -> Vec<GitCommit> {
    complete_records(out).filter_map(|record| parse_commit(&record.split(FIELD_SEP).collect::<Vec<_>>())).collect()
}

/// Revisioni da percorrere: tutto, o un riferimento validato.
fn revision_args(filter: &GitLogFilter) -> Result<Vec<&str>, String> {
    Ok(match filter {
        // `--all` includerebbe lo stash e le note, che non sono storia del progetto.
        GitLogFilter::All => vec!["--exclude=refs/stash", "--exclude=refs/notes/*", "--all"],
        GitLogFilter::Branch { name } => vec![input::ref_name(name)?],
    })
}

/// Una pagina di storia, dal piu' recente. Ordine di git per data (non `--topo-order`, che
/// percorre tutta la storia anche per una pagina): un genitore puo' comparire prima del
/// figlio solo con orologi sfasati.
pub fn log(runner: &dyn GitRunner, filter: &GitLogFilter, skip: u32, limit: u32) -> Result<Vec<GitCommit>, String> {
    let (skip, limit) = input::log_page(skip, limit)?;
    let (skip, limit) = (format!("--skip={skip}"), format!("--max-count={limit}"));
    let format = format!("--format={COMMIT_FIELDS_FORMAT}%x1e");
    let mut args = vec!["log", "--decorate=full", "--no-show-signature", &format, &skip, &limit];
    args.extend(revision_args(filter)?);
    // Dopo le revisioni: quello che precede e' una revisione, mai un percorso.
    args.push("--");
    run_ok(runner, "git log", &args, list_cap()).map(|out| parse_log(&out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;

    fn record(fields: [&str; COMMIT_FIELD_COUNT]) -> String {
        format!("{}{RECORD_SEP}\n", fields.join(&FIELD_SEP.to_string()))
    }

    const H1: &str = "1111111111111111111111111111111111111111";
    const H2: &str = "2222222222222222222222222222222222222222";

    #[test]
    fn parses_commits_with_spaces_unicode_and_merge_parents() {
        let out =
            record([H1, &format!("{H2} {H1}"), "Ana María", "ana@x.io", "1700000000", "", "Fix: più spazi  e `code`"])
                + &record([H2, "", "Bob", "b@x.io", "1600000000", "", "Root"]);
        let commits = parse_log(&out);
        assert_eq!(commits.len(), 2);
        let c = &commits[0];
        assert_eq!((c.hash.as_str(), c.short.as_str()), (H1, "1111111"));
        assert_eq!(c.parents, [H2, H1]);
        assert_eq!((c.author_name.as_str(), c.author_email.as_str()), ("Ana María", "ana@x.io"));
        assert_eq!(c.date, 1_700_000_000_000);
        assert_eq!(c.subject, "Fix: più spazi  e `code`");
        assert!(commits[1].parents.is_empty(), "il commit radice non ha genitori");
    }

    #[test]
    fn empty_output_is_an_empty_history() {
        assert!(parse_log("").is_empty());
    }

    #[test]
    fn malformed_and_truncated_records_are_skipped() {
        let good = record([H1, "", "A", "a@x", "1", "", "ok"]);
        let bad_date = record([H2, "", "A", "a@x", "yesterday", "", "bad"]);
        let few_fields = format!("{H2}{FIELD_SEP}only{RECORD_SEP}\n");
        let truncated = format!("{H2}{FIELD_SEP}{FIELD_SEP}A{FIELD_SEP}a@x{FIELD_SEP}1{FIELD_SEP}{FIELD_SEP}cut off");
        let commits = parse_log(&format!("{good}{bad_date}{few_fields}{truncated}"));
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].subject, "ok");
    }

    #[test]
    fn decorations_map_to_branches_remotes_and_tags() {
        let refs = parse_refs(
            "HEAD -> refs/heads/main, tag: refs/tags/v1.0, refs/remotes/origin/main, refs/remotes/origin/HEAD, refs/stash, refs/heads/task/t-1",
        );
        let summary: Vec<_> = refs.iter().map(|r| (r.name.as_str(), r.kind, r.is_head)).collect();
        assert_eq!(
            summary,
            [
                ("main", GitRefKind::Branch, true),
                ("v1.0", GitRefKind::Tag, false),
                ("origin/main", GitRefKind::Remote, false),
                ("task/t-1", GitRefKind::Branch, false),
            ]
        );
    }

    #[test]
    fn detached_head_is_a_ref_of_its_own() {
        let refs = parse_refs("HEAD, refs/heads/other");
        assert_eq!(refs[0], GitRef { name: "HEAD".into(), kind: GitRefKind::Head, is_head: true });
        assert!(parse_refs("").is_empty());
    }

    #[test]
    fn all_branches_filter_excludes_stash_and_notes() {
        let runner = FakeRunner::new().on(&["log"], "");
        log(&runner, &GitLogFilter::All, 20, 50).unwrap();
        let call = &runner.calls()[0];
        assert!(call.contains(&"--all".to_string()) && call.contains(&"--exclude=refs/stash".to_string()));
        assert!(call.contains(&"--skip=20".to_string()) && call.contains(&"--max-count=50".to_string()));
        assert_eq!(call.last().unwrap(), "--", "dopo le revisioni, mai percorsi");
    }

    #[test]
    fn a_branch_filter_passes_only_the_validated_name() {
        let runner = FakeRunner::new().on(&["log"], "");
        log(&runner, &GitLogFilter::Branch { name: "origin/feat/x".into() }, 0, 500).unwrap();
        let call = &runner.calls()[0];
        assert!(call.contains(&"--max-count=200".to_string()), "il limite e' ridotto al massimo: {call:?}");
        assert_eq!(&call[call.len() - 2..], ["origin/feat/x", "--"]);
    }

    #[test]
    fn rejected_filters_never_reach_git() {
        let runner = FakeRunner::new();
        for name in ["--output=/tmp/x", "-n1", "a b", "a..b", ""] {
            assert!(log(&runner, &GitLogFilter::Branch { name: name.into() }, 0, 10).is_err(), "{name:?}");
        }
        assert!(log(&runner, &GitLogFilter::All, 5_000_000, 10).is_err());
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn git_failures_carry_context() {
        let runner = FakeRunner::new().on_fail(&["log"], "fatal: bad revision 'nope'");
        let err = log(&runner, &GitLogFilter::Branch { name: "nope".into() }, 0, 10).unwrap_err();
        assert!(err.starts_with("git log:") && err.contains("bad revision"), "{err}");
    }
}
