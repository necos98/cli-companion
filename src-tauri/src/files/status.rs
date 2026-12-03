//! Cambiamenti git della radice sfogliata: `git status --porcelain=v1 -z`.
//!
//! Ipotesi: la radice e' la cartella principale del repository (un repository del
//! workspace o un worktree di task), perche' porcelain scrive i percorsi relativi
//! alla radice del repository, non alla cartella da cui si lancia git.

use super::dto::{FilesGitChange, FilesGitState, FilesGitStatus};
use crate::automation::OutputCap;
use crate::git::runner::{failure, GitRunner, LIST_OUTPUT_BYTES, NOT_A_REPO_MARKER};

/// Lunghezza del prefisso `XY ` di ogni record.
const CODE_PREFIX_LEN: usize = 3;
const CONFLICT_CODE: char = 'U';
const RENAME_CODES: [char; 2] = ['R', 'C'];

/// Cambiamenti della radice. Una cartella che non e' un repository non e' un errore: `is_repo == false`.
pub fn git_status(runner: &dyn GitRunner) -> Result<FilesGitStatus, String> {
    let args = ["status", "--porcelain=v1", "-z", "--untracked-files=normal"];
    let out = runner.run(&args, OutputCap::head(LIST_OUTPUT_BYTES))?;
    if out.ok {
        let (changes, truncated) = parse_status(&out.stdout, LIST_OUTPUT_BYTES)?;
        return Ok(FilesGitStatus { is_repo: true, changes, truncated });
    }
    if out.stderr.contains(NOT_A_REPO_MARKER) {
        return Ok(FilesGitStatus::default());
    }
    Err(failure("git status", &out))
}

/// Record `XY <percorso>\0`; per rinomine e copie segue un record con il percorso di
/// origine (che si salta: conta il nuovo). Se l'output e' stato tagliato dal tetto
/// (`cap`) l'ultimo record e' incompleto: si scarta e il risultato e' `truncated`.
fn parse_status(out: &str, cap: usize) -> Result<(Vec<FilesGitChange>, bool), String> {
    let complete = out.rfind('\0').map_or("", |end| &out[..end]);
    let mut records = complete.split_terminator('\0');
    let mut changes = Vec::new();
    while let Some(record) = records.next() {
        let Some((x, y, path)) = split_record(record) else {
            return Err(format!("git status: record inatteso: {}", crate::validate::clip(record)));
        };
        if RENAME_CODES.contains(&x) || RENAME_CODES.contains(&y) {
            records.next();
        }
        if let Some(state) = state_of(x, y) {
            changes.push(FilesGitChange { path: path.to_string(), state });
        }
    }
    Ok((changes, out.len() > cap))
}

/// `XY percorso` -> (X, Y, percorso).
fn split_record(record: &str) -> Option<(char, char, &str)> {
    let mut chars = record.chars();
    let (x, y, space) = (chars.next()?, chars.next()?, chars.next()?);
    let path = record.get(CODE_PREFIX_LEN..).filter(|p| space == ' ' && !p.is_empty())?;
    Some((x, y, path))
}

/// Stato di una coppia di codici. Precedenza: conflitto, rinomina, rimozione, aggiunta;
/// ogni altra combinazione (`M`, `T`, miste indice/albero) e' una modifica. Gli ignorati
/// (`!!`) non sono cambiamenti.
fn state_of(x: char, y: char) -> Option<FilesGitState> {
    Some(match (x, y) {
        ('!', '!') => return None,
        ('?', '?') => FilesGitState::Untracked,
        ('A', 'A') | ('D', 'D') => FilesGitState::Conflict,
        _ if x == CONFLICT_CODE || y == CONFLICT_CODE => FilesGitState::Conflict,
        _ if RENAME_CODES.contains(&x) || RENAME_CODES.contains(&y) => FilesGitState::Renamed,
        _ if x == 'D' || y == 'D' => FilesGitState::Deleted,
        _ if x == 'A' || y == 'A' => FilesGitState::Added,
        _ => FilesGitState::Modified,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;
    use FilesGitState::{Added, Conflict, Deleted, Modified, Renamed, Untracked};

    fn nul(records: &[&str]) -> String {
        records.iter().map(|r| format!("{r}\0")).collect()
    }

    fn parse(records: &[&str]) -> Vec<(String, FilesGitState)> {
        let out = nul(records);
        let (changes, truncated) = parse_status(&out, out.len()).unwrap();
        assert!(!truncated);
        changes.into_iter().map(|c| (c.path, c.state)).collect()
    }

    fn change(path: &str, state: FilesGitState) -> (String, FilesGitState) {
        (path.to_string(), state)
    }

    #[test]
    fn maps_every_code_to_a_state() {
        let got = parse(&[
            " M src/a.rs",
            "M  src/staged.rs",
            "MM src/both.rs",
            " T src/type.rs",
            "A  new.rs",
            " A intent.rs",
            "AM added-then-edited.rs",
            " D gone.rs",
            "D  staged-gone.rs",
            "MD edited-then-removed.rs",
            "?? untracked.txt",
        ]);
        assert_eq!(
            got,
            [
                change("src/a.rs", Modified),
                change("src/staged.rs", Modified),
                change("src/both.rs", Modified),
                change("src/type.rs", Modified),
                change("new.rs", Added),
                change("intent.rs", Added),
                change("added-then-edited.rs", Added),
                change("gone.rs", Deleted),
                change("staged-gone.rs", Deleted),
                change("edited-then-removed.rs", Deleted),
                change("untracked.txt", Untracked),
            ]
        );
    }

    #[test]
    fn conflicts_in_any_column_and_the_symmetric_cases() {
        let got =
            parse(&["UU both.rs", "AA both-added.rs", "DD both-deleted.rs", "AU ours.rs", "UD theirs.rs", "DU x.rs"]);
        assert!(got.iter().all(|(_, s)| *s == Conflict), "{got:?}");
        assert_eq!(got.len(), 6);
    }

    #[test]
    fn renames_report_the_new_path_and_skip_the_origin_record() {
        let got = parse(&[
            "R  dir with space/new.txt",
            "old name.txt",
            "RM renamed-and-edited.rs",
            "origin.rs",
            "C  copy.rs",
            "source.rs",
            "?? after.txt",
        ]);
        assert_eq!(
            got,
            [
                change("dir with space/new.txt", Renamed),
                change("renamed-and-edited.rs", Renamed),
                change("copy.rs", Renamed),
                change("after.txt", Untracked),
            ]
        );
    }

    #[test]
    fn an_origin_that_looks_like_a_record_is_still_skipped() {
        let got = parse(&["R  b.txt", "?? a.txt", " M c.txt"]);
        assert_eq!(got, [change("b.txt", Renamed), change("c.txt", Modified)]);
    }

    #[test]
    fn a_collapsed_untracked_folder_keeps_its_trailing_slash() {
        assert_eq!(
            parse(&["?? build/", "?? a b/c.txt"]),
            [change("build/", Untracked), change("a b/c.txt", Untracked)]
        );
    }

    #[test]
    fn ignored_entries_are_not_changes() {
        assert_eq!(parse(&["!! target/", " M a.rs"]), [change("a.rs", Modified)]);
    }

    #[test]
    fn a_clean_repository_has_no_changes() {
        assert!(parse(&[]).is_empty());
    }

    #[test]
    fn a_malformed_record_is_an_error() {
        for bad in ["x", "M", "M ", "MMx a.rs", " M "] {
            let out = nul(&[bad]);
            assert!(parse_status(&out, out.len()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn output_cut_by_the_cap_drops_the_partial_record_and_is_truncated() {
        let out = " M a.rs\0 M b.rs\0 M c.r";
        let (changes, truncated) = parse_status(out, out.len() - 1).unwrap();
        assert_eq!(changes.len(), 2);
        assert!(truncated);
    }

    #[test]
    fn asks_git_for_a_machine_readable_status_with_untracked_files() {
        let runner = FakeRunner::new().on(&["status"], &nul(&[" M a.rs"]));
        let status = git_status(&runner).unwrap();
        assert_eq!(runner.calls(), [["status", "--porcelain=v1", "-z", "--untracked-files=normal"]]);
        assert!(status.is_repo && !status.truncated);
        assert_eq!(status.changes, [FilesGitChange { path: "a.rs".into(), state: Modified }]);
    }

    #[test]
    fn a_folder_that_is_not_a_repo_is_not_an_error() {
        let runner = FakeRunner::new()
            .on_fail(&["status"], "fatal: not a git repository (or any of the parent directories): .git");
        assert_eq!(git_status(&runner).unwrap(), FilesGitStatus::default());
    }

    #[test]
    fn other_git_failures_are_reported_with_context() {
        let runner = FakeRunner::new().on_fail(&["status"], "fatal: detected dubious ownership");
        let err = git_status(&runner).unwrap_err();
        assert!(err.starts_with("git status:") && err.contains("dubious ownership"), "{err}");
    }
}
