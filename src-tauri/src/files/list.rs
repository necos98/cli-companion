//! Elenco di una cartella: lettura fisica, esclusioni, ordine e tetto.

use super::dto::{FilesEntry, FilesEntryKind, FilesListing};
use super::fs::{FileSystem, RawEntry, RawListing};
use super::ignored;
use super::root::Root;
use crate::git::runner::GitRunner;
use crate::validate::is_service_name;

/// Voci oltre le quali l'elenco di una cartella si taglia.
pub const MAX_LIST_ENTRIES: usize = 10_000;

/// Elenca `rel` (gia' validato) sotto la radice. In un repository git le voci ignorate
/// seguono `.gitignore`; altrimenti valgono le regole fisse. Con `show_ignored` le voci
/// ignorate restano nell'elenco, marcate.
pub fn list_directory(
    fs: &dyn FileSystem,
    git: &dyn GitRunner,
    root: &Root,
    rel: &[&str],
    show_ignored: bool,
) -> Result<FilesListing, String> {
    let dir = root.locate(fs, rel)?;
    let raw = fs.list_dir(&dir.path)?;
    // Percorsi reali: git non risale i link simbolici ("beyond a symbolic link").
    let ignored = ignored::query(git, &dir.rel)?;
    let is_ignored = |entry: &RawEntry| match &ignored {
        Some(set) => set.is_ignored(&dir.rel, entry),
        None => ignored::is_heuristically_ignored(entry),
    };
    Ok(build_listing(raw, is_ignored, show_ignored))
}

/// Toglie le cartelle di servizio, marca o toglie le voci ignorate, ordina (cartelle
/// prima, poi il resto, senza distinguere le maiuscole) e taglia a `MAX_LIST_ENTRIES`.
fn build_listing(raw: RawListing, is_ignored: impl Fn(&RawEntry) -> bool, show_ignored: bool) -> FilesListing {
    let mut entries: Vec<FilesEntry> = raw
        .entries
        .into_iter()
        .filter(|e| !is_service_name(&e.name))
        .map(|e| FilesEntry { ignored: is_ignored(&e), name: e.name, kind: e.kind, size: e.size })
        .filter(|e| show_ignored || !e.ignored)
        .collect();
    entries.sort_by_cached_key(|e| (e.kind != FilesEntryKind::Dir, e.name.to_lowercase(), e.name.clone()));
    let truncated = raw.truncated || entries.len() > MAX_LIST_ENTRIES;
    entries.truncate(MAX_LIST_ENTRIES);
    FilesListing { entries, truncated }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::ignored::IgnoredSet;
    use crate::files::testing::FakeFileSystem;
    use crate::git::testing::FakeRunner;
    use crate::platform::TargetKind;
    use FilesEntryKind::{Dir, File, Symlink};

    fn raw(name: &str, kind: FilesEntryKind) -> RawEntry {
        RawEntry { name: name.to_string(), kind, size: if kind == File { 10 } else { 0 } }
    }

    fn listing(entries: Vec<RawEntry>) -> RawListing {
        RawListing { entries, truncated: false }
    }

    fn names(l: &FilesListing) -> Vec<&str> {
        l.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn no_ignores(_: &RawEntry) -> bool {
        false
    }

    #[test]
    fn folders_come_first_then_files_alphabetically_ignoring_case() {
        let raw = listing(vec![
            raw("b.txt", File),
            raw("Zeta", Dir),
            raw("A.txt", File),
            raw("alpha", Dir),
            raw("link", Symlink),
            raw("C.txt", File),
        ]);
        let l = build_listing(raw, no_ignores, false);
        assert_eq!(names(&l), ["alpha", "Zeta", "A.txt", "b.txt", "C.txt", "link"]);
        assert!(!l.truncated);
    }

    #[test]
    fn names_that_differ_only_by_case_keep_a_stable_order() {
        let l = build_listing(listing(vec![raw("a", File), raw("A", File)]), no_ignores, false);
        assert_eq!(names(&l), ["A", "a"]);
    }

    #[test]
    fn service_folders_never_appear() {
        let l = build_listing(
            listing(vec![
                raw(".git", Dir),
                raw(".git", File),
                raw(".worktrees", Dir),
                raw(".GIT", Dir),
                raw(".gitignore", File),
            ]),
            no_ignores,
            true,
        );
        assert_eq!(names(&l), [".gitignore"]);
    }

    #[test]
    fn ignored_entries_are_dropped_or_flagged() {
        let set = IgnoredSet::parse("dist/\0app.log\0");
        let entries = || listing(vec![raw("dist", Dir), raw("src", Dir), raw("app.log", File), raw("a.rs", File)]);
        let hidden = build_listing(entries(), |e| set.is_ignored(&[], e), false);
        assert_eq!(names(&hidden), ["src", "a.rs"]);
        assert!(hidden.entries.iter().all(|e| !e.ignored));
        let shown = build_listing(entries(), |e| set.is_ignored(&[], e), true);
        let flags: Vec<_> = shown.entries.iter().map(|e| (e.name.as_str(), e.ignored)).collect();
        assert_eq!(flags, [("dist", true), ("src", false), ("a.rs", false), ("app.log", true)]);
    }

    #[test]
    fn sizes_are_those_of_files_only() {
        let l = build_listing(listing(vec![raw("d", Dir), raw("f", File), raw("l", Symlink)]), no_ignores, false);
        let sizes: Vec<_> = l.entries.iter().map(|e| e.size).collect();
        assert_eq!(sizes, [0, 10, 0]);
    }

    #[test]
    fn a_huge_folder_is_cut_at_the_cap_after_sorting() {
        let mut entries: Vec<RawEntry> = (0..MAX_LIST_ENTRIES + 5).map(|i| raw(&format!("f{i:06}"), File)).collect();
        entries.push(raw("zzz-dir", Dir));
        let l = build_listing(listing(entries), no_ignores, false);
        assert_eq!(l.entries.len(), MAX_LIST_ENTRIES);
        assert!(l.truncated);
        assert_eq!(l.entries[0].name, "zzz-dir", "le cartelle non si perdono nel taglio");
    }

    #[test]
    fn a_folder_exactly_at_the_cap_is_not_truncated() {
        let entries: Vec<RawEntry> = (0..MAX_LIST_ENTRIES).map(|i| raw(&format!("f{i}"), File)).collect();
        let l = build_listing(listing(entries), no_ignores, false);
        assert_eq!((l.entries.len(), l.truncated), (MAX_LIST_ENTRIES, false));
    }

    #[test]
    fn a_listing_cut_by_the_disk_layer_stays_truncated() {
        let l = build_listing(RawListing { entries: vec![raw("a", File)], truncated: true }, no_ignores, false);
        assert!(l.truncated);
    }

    fn root() -> Root {
        Root { kind: TargetKind::Wsl, dir: "/r".to_string() }
    }

    #[test]
    fn in_a_repo_the_ignored_set_comes_from_git() {
        let fs = FakeFileSystem::default().dir("/r/src", vec![raw("a.rs", File), raw("gen.rs", File)]);
        let git = FakeRunner::new().on(&["--literal-pathspecs"], "src/gen.rs\0");
        let l = list_directory(&fs, &git, &root(), &["src"], false).unwrap();
        assert_eq!(names(&l), ["a.rs"]);
        assert_eq!(git.calls()[0].last().map(String::as_str), Some("src/"));
    }

    #[test]
    fn outside_a_repo_hidden_folders_and_node_modules_are_hidden() {
        let fs = FakeFileSystem::default()
            .dir("/r", vec![raw(".cache", Dir), raw("node_modules", Dir), raw(".env", File), raw("src", Dir)]);
        let git = FakeRunner::new().on_fail(&["--literal-pathspecs"], "fatal: not a git repository");
        assert_eq!(names(&list_directory(&fs, &git, &root(), &[], false).unwrap()), ["src", ".env"]);
        let all = list_directory(&fs, &git, &root(), &[], true).unwrap();
        assert_eq!(all.entries.iter().filter(|e| e.ignored).count(), 2);
    }

    #[test]
    fn git_is_asked_about_the_real_folder_not_the_symlink() {
        let fs = FakeFileSystem::default().link("/r/lnk", "/r/real").dir("/r/real", vec![raw("a", File)]);
        let git = FakeRunner::new().on(&["--literal-pathspecs"], "");
        list_directory(&fs, &git, &root(), &["lnk"], false).unwrap();
        assert_eq!(git.calls()[0].last().map(String::as_str), Some("real/"));
    }

    #[test]
    fn a_folder_outside_the_root_is_refused_before_any_listing() {
        let fs = FakeFileSystem::default().link("/r/out", "/etc").dir("/etc", vec![raw("passwd", File)]);
        let git = FakeRunner::new();
        assert!(list_directory(&fs, &git, &root(), &["out"], false).is_err());
        assert!(git.calls().is_empty());
    }
}
