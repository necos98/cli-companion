//! Dettaglio di un commit (messaggio e file toccati) e diff di un file.

use super::dto::{GitCommitDetail, GitFileChange, GitFileDiff, GitFileStatus};
use super::input;
use super::log::{parse_commit, COMMIT_FIELDS_FORMAT, COMMIT_FIELD_COUNT, FIELD_SEP, RECORD_SEP};
use super::runner::{failure, list_cap, run_ok, GitRunner};
use crate::automation::OutputCap;
use std::collections::HashMap;

/// File elencati al massimo per commit (un commit enorme non deve riempire l'interfaccia).
pub const MAX_FILES: usize = 1000;
/// Byte e righe massimi di un diff: oltre, `truncated`.
pub const MAX_DIFF_BYTES: usize = 200 * 1024;
pub const MAX_DIFF_LINES: usize = 3000;
/// Numstat di un file binario: `-\t-\t<path>`.
const BINARY_COUNT: &str = "-";
const NUMSTAT_FIELDS: usize = 3;

/// Corpo del messaggio, dopo gli altri campi del commit.
const DETAIL_FORMAT_SUFFIX: &str = "%x1f%b%x1e";

/// Diff del commit contro il primo genitore (anche per i merge e per il commit radice);
/// `-M` rileva i rename.
const DIFF_BASE_ARGS: [&str; 5] = ["show", "--format=", "-M", "--first-parent", "--no-ext-diff"];

/// `--numstat -z`: `<aggiunte>\t<rimozioni>\t<percorso>\0`; per un rename il percorso e' vuoto e
/// seguono `<origine>\0<destinazione>\0`.
struct Numstat {
    additions: u32,
    deletions: u32,
    binary: bool,
}

fn parse_numstat(out: &str) -> HashMap<String, Numstat> {
    let mut stats = HashMap::new();
    let mut records = out.split('\0');
    while let Some(rec) = records.next() {
        let fields: Vec<&str> = rec.splitn(NUMSTAT_FIELDS, '\t').collect();
        let [added, deleted, path] = fields[..] else {
            continue;
        };
        let path = if path.is_empty() {
            // Rename: origine (scartata: la chiave e' la destinazione) e destinazione.
            records.next();
            match records.next() {
                Some(new_path) => new_path,
                None => break,
            }
        } else {
            path
        };
        let binary = added == BINARY_COUNT && deleted == BINARY_COUNT;
        let count = |n: &str| n.parse().unwrap_or(0);
        stats.insert(path.to_string(), Numstat { additions: count(added), deletions: count(deleted), binary });
    }
    stats
}

/// Stato di un file da `--name-status`: `A`, `M`, `D`, `R<n>`, `C<n>`, `T`.
fn file_status(code: &str) -> GitFileStatus {
    match code.chars().next() {
        Some('A' | 'C') => GitFileStatus::A,
        Some('D') => GitFileStatus::D,
        Some('R') => GitFileStatus::R,
        _ => GitFileStatus::M,
    }
}

/// `--name-status -z`: `<stato>\0<percorso>\0`; rename e copie hanno due percorsi (origine, destinazione).
fn parse_files(name_status: &str, numstat: &str) -> Vec<GitFileChange> {
    let stats = parse_numstat(numstat);
    let mut files = Vec::new();
    let mut records = name_status.split('\0').filter(|r| !r.is_empty());
    while let Some(code) = records.next() {
        let has_two_paths = matches!(code.chars().next(), Some('R' | 'C'));
        let first = records.next();
        let (old_path, path) = match (has_two_paths, first) {
            (true, Some(old)) => (Some(old), records.next()),
            (false, path) => (None, path),
            (true, None) => (None, None),
        };
        let Some(path) = path else { break };
        let stat = stats.get(path);
        files.push(GitFileChange {
            path: path.to_string(),
            old_path: old_path.map(str::to_string),
            status: file_status(code),
            additions: stat.map_or(0, |s| s.additions),
            deletions: stat.map_or(0, |s| s.deletions),
            binary: stat.is_some_and(|s| s.binary),
        });
    }
    files
}

/// Primo record completo di `git show -s --format=<campi>%x1f%b%x1e`: commit e corpo.
fn parse_detail_header(out: &str) -> Option<(super::dto::GitCommit, String)> {
    let record = out.split(RECORD_SEP).next().filter(|_| out.contains(RECORD_SEP))?;
    let fields: Vec<&str> = record.splitn(COMMIT_FIELD_COUNT + 1, FIELD_SEP).collect();
    let commit = parse_commit(&fields)?;
    let body = fields.get(COMMIT_FIELD_COUNT).map_or("", |b| b.trim()).to_string();
    Some((commit, body))
}

/// Messaggio completo e file toccati di un commit.
pub fn commit_detail(runner: &dyn GitRunner, hash: &str) -> Result<GitCommitDetail, String> {
    let hash = input::commit_hash(hash)?;
    let format = format!("--format={COMMIT_FIELDS_FORMAT}{DETAIL_FORMAT_SUFFIX}");
    let header = run_ok(
        runner,
        "git show",
        &["show", "-s", "--decorate=full", "--no-show-signature", &format, &hash, "--"],
        list_cap(),
    )?;
    let (commit, body) = parse_detail_header(&header).ok_or_else(|| format!("commit {hash} non leggibile"))?;
    let numstat = run_ok(runner, "git show --numstat", &diff_args("--numstat", &hash), list_cap())?;
    let name_status = run_ok(runner, "git show --name-status", &diff_args("--name-status", &hash), list_cap())?;
    let mut files = parse_files(&name_status, &numstat);
    let files_truncated = files.len() > MAX_FILES;
    files.truncate(MAX_FILES);
    Ok(GitCommitDetail { commit, body, files, files_truncated })
}

fn diff_args<'a>(output: &'a str, hash: &'a str) -> Vec<&'a str> {
    let mut args = DIFF_BASE_ARGS.to_vec();
    args.extend(["-z", output, hash, "--"]);
    args
}

/// Taglia il diff a `MAX_DIFF_LINES` righe (alla riga intera, mai a meta') e dice se ha tagliato.
fn limit_lines(diff: &str) -> (String, bool) {
    match diff.match_indices('\n').nth(MAX_DIFF_LINES - 1) {
        Some((end, _)) if end + 1 < diff.len() => (diff[..=end].to_string(), true),
        _ => (diff.to_string(), false),
    }
}

/// Diff unificato di `path` nel commit `hash`, troncato a `MAX_DIFF_BYTES` / `MAX_DIFF_LINES`.
/// Per un file rinominato `old_path` e' l'origine: con entrambi i percorsi git
/// riconosce il rename e mostra solo le righe cambiate, non il file tutto aggiunto.
pub fn file_diff(
    runner: &dyn GitRunner,
    hash: &str,
    path: &str,
    old_path: Option<&str>,
) -> Result<GitFileDiff, String> {
    let hash = input::commit_hash(hash)?;
    let path = input::repo_path(path)?;
    let old_path = old_path.map(input::repo_path).transpose()?;
    // `--literal-pathspecs`: un percorso come `:(top)x` o `*.rs` e' un nome di file, non un filtro.
    let mut args = vec!["--literal-pathspecs"];
    args.extend(DIFF_BASE_ARGS);
    args.extend(["--no-textconv", "--patch", &hash, "--", path]);
    args.extend(old_path);
    let out = runner.run(&args, OutputCap::head(MAX_DIFF_BYTES))?;
    if !out.ok {
        return Err(failure("git show", &out));
    }
    let (diff, line_truncated) = limit_lines(&cut_at_line_end(&out.stdout, out.truncated));
    Ok(GitFileDiff { diff, truncated: out.truncated || line_truncated })
}

/// Con il troncamento per byte l'ultima riga e' parziale: si scarta.
fn cut_at_line_end(out: &str, truncated: bool) -> String {
    match (truncated, out.rfind('\n')) {
        (true, Some(end)) => out[..=end].to_string(),
        (true, None) => String::new(),
        (false, _) => out.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;

    const HASH: &str = "8a2805f0fb727c2c5bd603cd414f880f7ee2c19a";

    #[test]
    fn numstat_covers_text_binary_and_renames() {
        let out = "1\t0\ta b.txt\0-\t-\tbin.dat\0 0\t0\t\0old.txt\0new.txt\0".replace(" 0\t0", "0\t0");
        let stats = parse_numstat(&out);
        assert_eq!((stats["a b.txt"].additions, stats["a b.txt"].deletions, stats["a b.txt"].binary), (1, 0, false));
        assert!(stats["bin.dat"].binary);
        assert!(
            stats.contains_key("new.txt") && !stats.contains_key("old.txt"),
            "il rename e' indicizzato per destinazione"
        );
        assert_eq!(stats.len(), 3);
    }

    #[test]
    fn files_merge_status_and_counts_including_renames() {
        let name_status = "M\0a b.txt\0A\0bin.dat\0R100\0old.txt\0new.txt\0D\0gone.txt\0";
        let numstat =
            ["1\t2\ta b.txt", "-\t-\tbin.dat", "0\t0\t", "old.txt", "new.txt", "5\t6\tgone.txt", ""].join("\0");
        let files = parse_files(name_status, &numstat);
        let summary: Vec<_> = files
            .iter()
            .map(|f| (f.path.as_str(), f.old_path.as_deref(), f.status, f.additions, f.deletions, f.binary))
            .collect();
        assert_eq!(
            summary,
            [
                ("a b.txt", None, GitFileStatus::M, 1, 2, false),
                ("bin.dat", None, GitFileStatus::A, 0, 0, true),
                ("new.txt", Some("old.txt"), GitFileStatus::R, 0, 0, false),
                ("gone.txt", None, GitFileStatus::D, 5, 6, false),
            ]
        );
    }

    #[test]
    fn type_changes_and_copies_map_to_the_four_statuses() {
        assert_eq!(file_status("T"), GitFileStatus::M);
        assert_eq!(file_status("C075"), GitFileStatus::A);
        assert_eq!(file_status("?"), GitFileStatus::M);
    }

    #[test]
    fn a_commit_without_files_has_an_empty_list() {
        assert!(parse_files("", "").is_empty());
    }

    #[test]
    fn truncated_name_status_does_not_panic() {
        assert_eq!(parse_files("R100\0old.txt\0", "").len(), 0);
        assert_eq!(parse_files("M\0", "").len(), 0);
    }

    fn header(body: &str) -> String {
        let f = FIELD_SEP;
        format!("{HASH}{f}p1{f}Ana{f}a@x{f}1700000000{f}HEAD -> refs/heads/main{f}Subject line{f}{body}{RECORD_SEP}\n")
    }

    #[test]
    fn detail_header_has_commit_and_body_with_blank_lines() {
        let (commit, body) = parse_detail_header(&header("First para\n\nSecond para\n")).unwrap();
        assert_eq!(
            (commit.subject.as_str(), commit.parents.as_slice()),
            ("Subject line", ["p1".to_string()].as_slice())
        );
        assert!(commit.refs[0].is_head);
        assert_eq!(body, "First para\n\nSecond para");
    }

    #[test]
    fn detail_header_tolerates_an_empty_body_and_rejects_garbage() {
        assert_eq!(parse_detail_header(&header("")).unwrap().1, "");
        assert!(parse_detail_header("").is_none());
        assert!(parse_detail_header("not a record").is_none());
    }

    #[test]
    fn commit_detail_combines_the_three_git_calls() {
        let runner = FakeRunner::new()
            .on(&["show", "-s"], &header("Body"))
            .on(&["show", "--format=", "-M", "--first-parent", "--no-ext-diff", "-z", "--numstat"], "3\t1\tsrc/a.rs\0")
            .on(
                &["show", "--format=", "-M", "--first-parent", "--no-ext-diff", "-z", "--name-status"],
                "M\0src/a.rs\0",
            );
        let detail = commit_detail(&runner, &HASH.to_uppercase()).unwrap();
        assert_eq!(detail.body, "Body");
        assert_eq!((detail.files.len(), detail.files[0].additions, detail.files[0].deletions), (1, 3, 1));
        assert!(!detail.files_truncated);
        assert!(runner.calls().iter().all(|c| c.contains(&HASH.to_string())), "l'hash arriva normalizzato");
    }

    #[test]
    fn commit_detail_rejects_bad_hashes_without_running_git() {
        let runner = FakeRunner::new();
        for bad in ["", "abc", "--all", "HEAD", "zzzz"] {
            assert!(commit_detail(&runner, bad).is_err(), "{bad:?}");
        }
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn an_unknown_commit_is_an_error_with_context() {
        let runner = FakeRunner::new().on_fail(&["show"], "fatal: bad object deadbeef");
        let err = commit_detail(&runner, "deadbeef").unwrap_err();
        assert!(err.starts_with("git show:") && err.contains("bad object"), "{err}");
    }

    #[test]
    fn long_file_lists_are_cut_and_flagged() {
        let many = (0..=MAX_FILES).map(|i| format!("M\0f{i}.txt\0")).collect::<String>();
        let runner = FakeRunner::new().on(&["show", "-s"], &header("")).on(&["show", "--format="], &many);
        let detail = commit_detail(&runner, HASH).unwrap();
        assert_eq!(detail.files.len(), MAX_FILES);
        assert!(detail.files_truncated);
    }

    #[test]
    fn file_diff_passes_the_path_literally_after_the_separator() {
        let runner = FakeRunner::new().on(&["--literal-pathspecs", "show"], "diff --git a/x b/x\n");
        let diff = file_diff(&runner, HASH, ":(top)dir with space/é.rs", None).unwrap();
        assert_eq!(diff, GitFileDiff { diff: "diff --git a/x b/x\n".into(), truncated: false });
        let call = &runner.calls()[0];
        assert_eq!(&call[call.len() - 3..], [HASH, "--", ":(top)dir with space/é.rs"]);
    }

    #[test]
    fn file_diff_rejects_unsafe_input_without_running_git() {
        let runner = FakeRunner::new();
        assert!(file_diff(&runner, "nothex!", "a.txt", None).is_err());
        for path in ["", "../secret", "/etc/passwd", "a/../../b", "a\0b"] {
            assert!(file_diff(&runner, HASH, path, None).is_err(), "{path:?}");
        }
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn diffs_over_the_line_limit_are_cut_on_a_line_boundary() {
        let diff = "+line\n".repeat(MAX_DIFF_LINES + 10);
        let runner = FakeRunner::new().on(&["--literal-pathspecs"], &diff);
        let result = file_diff(&runner, HASH, "a.txt", None).unwrap();
        assert!(result.truncated);
        assert_eq!(result.diff.lines().count(), MAX_DIFF_LINES);
        assert!(result.diff.ends_with('\n'));
    }

    #[test]
    fn a_diff_of_exactly_the_line_limit_is_not_truncated() {
        let diff = "+line\n".repeat(MAX_DIFF_LINES);
        let runner = FakeRunner::new().on(&["--literal-pathspecs"], &diff);
        let result = file_diff(&runner, HASH, "a.txt", None).unwrap();
        assert!(!result.truncated);
        assert_eq!(result.diff, diff);
    }

    #[test]
    fn diffs_over_the_byte_limit_drop_the_partial_last_line() {
        let line = format!("+{}\n", "x".repeat(99));
        let diff = line.repeat(MAX_DIFF_BYTES / line.len() + 5);
        let runner = FakeRunner::new().on_truncated(&["--literal-pathspecs"], &diff[..MAX_DIFF_BYTES]);
        let result = file_diff(&runner, HASH, "a.txt", None).unwrap();
        assert!(result.truncated);
        assert!(result.diff.ends_with('\n') && result.diff.len() <= MAX_DIFF_BYTES);
    }

    #[test]
    fn truncation_follows_the_raw_bytes_not_the_text_length() {
        // Testo lossy di un diff non UTF-8: piu' lungo del tetto, ma i byte grezzi ci stavano.
        let diff = format!("+{}\n", "\u{FFFD}".repeat(MAX_DIFF_BYTES / 2));
        let runner = FakeRunner::new().on(&["--literal-pathspecs"], &diff);
        let result = file_diff(&runner, HASH, "a.txt", None).unwrap();
        assert!(!result.truncated);
        assert_eq!(result.diff, diff);
    }

    #[test]
    fn a_renamed_file_passes_both_paths_literally() {
        let runner = FakeRunner::new().on(&["--literal-pathspecs"], "");
        file_diff(&runner, HASH, "new name.rs", Some(":(top)old.rs")).unwrap();
        let call = &runner.calls()[0];
        assert_eq!(&call[call.len() - 3..], ["--", "new name.rs", ":(top)old.rs"]);
    }

    #[test]
    fn an_unsafe_old_path_is_rejected_without_running_git() {
        let runner = FakeRunner::new();
        for old in ["", "../secret", "/etc/passwd", "a\0b"] {
            assert!(file_diff(&runner, HASH, "a.txt", Some(old)).is_err(), "{old:?}");
        }
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn a_failing_diff_is_an_error() {
        let runner = FakeRunner::new().on_fail(&["--literal-pathspecs"], "fatal: bad object");
        assert!(file_diff(&runner, HASH, "a.txt", None).is_err());
    }
}
