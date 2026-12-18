//! Da dove riscaricare i repository di un workspace, letto da repository veri.

use super::state::Folder;
use crate::git::link::sources::{sources, RepoSource};
use crate::git::temp_repo::TempRepo;

const SECRET: &str = "ghp_0123456789abcdef";

#[test]
fn the_address_has_no_credentials_and_the_branch_is_the_default_one() {
    let repo = TempRepo::init("sources");
    repo.write("a.txt", b"a");
    repo.commit_all("a");
    repo.git(&["remote", "add", "origin", &format!("https://octo:{SECRET}@github.com/octo/app.git")]);
    repo.git(&["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
    repo.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/trunk"]);
    let found = sources(&Folder { dir: &repo, detected: &["."] });
    let address = "https://github.com/octo/app.git".to_string();
    assert_eq!(found.repositories, [RepoSource { repo: ".".into(), address, branch: Some("trunk".into()) }]);
    assert!(found.manual.is_empty() && !format!("{found:?}").contains(SECRET));
}

#[test]
fn what_cannot_be_downloaded_again_is_to_be_copied_by_hand() {
    let plain = TempRepo::folder("sources-plain");
    let local = TempRepo::init("sources-local");
    let missing = TempRepo::init("sources-no-origin");
    local.git(&["remote", "add", "origin", "C:/altrove/app.git"]);
    let mono = TempRepo::init("sources-mono");
    mono.git(&["remote", "add", "origin", "https://github.com/octo/mono.git"]);
    mono.write("parte/a.txt", b"a");
    let part = TempRepo { dir: mono.dir.join("parte") };
    for folder in [&plain, &local, &missing, &part] {
        let found = sources(&Folder { dir: folder, detected: &[] });
        assert!(found.repositories.is_empty() && found.manual.len() == 1, "{found:?}");
    }
}

#[test]
fn a_folder_of_repositories_lists_each_one() {
    let folder = TempRepo::folder("sources-group");
    for (name, origin) in [("app", "https://github.com/octo/app.git"), ("api", "git@github.com:octo/api.git")] {
        std::fs::create_dir_all(folder.dir.join(name)).unwrap();
        folder.git(&["-C", name, "init", "-q"]);
        folder.git(&["-C", name, "remote", "add", "origin", origin]);
    }
    let found = sources(&Folder { dir: &folder, detected: &["app", "api"] });
    let repos: Vec<&str> = found.repositories.iter().map(|s| s.repo.as_str()).collect();
    assert_eq!((repos, found.manual.len()), (vec!["app", "api"], 0));
}
