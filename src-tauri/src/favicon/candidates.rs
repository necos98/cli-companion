//! Dove si cerca la favicon di un workspace e in che ordine. Puro: un elenco fisso
//! di percorsi relativi alla radice del workspace, mai fuori da essa, mai la rete.
//!
//! Priorita', per ogni cartella base (prima la radice, poi i repository configurati
//! del workspace, in ordine alfabetico):
//! 1. le icone dichiarate da `index.html` e `public/index.html` (`<link rel="icon">`,
//!    vedi `html`), nell'ordine delle pagine;
//! 2. `favicon.svg`, `favicon.png`, `favicon.ico` in `public/`, `static/`, `app/`,
//!    `src/app/`, `src/`, `assets/` e nella base, cartella per cartella;
//! 3. senza favicon, l'icona del progetto: prima quelle di un'app Tauri
//!    (`src-tauri/icons/32x32.png`, poi `icon.png`), poi `apple-touch-icon.png`,
//!    `icon.svg`, `icon.png`, `logo.svg`, `logo.png` nelle cartelle del punto 2 e nelle
//!    loro cartelle di immagini (`public/images`, `public/img`, `assets/images`,
//!    `assets/img`), cartella per cartella.

use crate::files::rel_path;
use crate::validate::normalize_repo;
use crate::workspaces::Workspace;
use std::collections::BTreeSet;

/// Pagine HTML che possono dichiarare l'icona, relative alla base.
const PAGES: [&str; 2] = ["index.html", "public/index.html"];
/// Cartelle in cui si cerca un file `favicon.*`, relative alla base (`""` = la base).
const ICON_DIRS: [&str; 7] = ["public", "static", "app", "src/app", "src", "assets", ""];
/// Nomi di una favicon, nell'ordine in cui si provano in ogni cartella.
const ICON_NAMES: [&str; 3] = ["favicon.svg", "favicon.png", "favicon.ico"];
/// Icone di un'app Tauri, relative alla base.
const TAURI_ICONS: [&str; 2] = ["src-tauri/icons/32x32.png", "src-tauri/icons/icon.png"];
/// Cartelle di immagini in cui si cerca anche l'icona del progetto, oltre a `ICON_DIRS`.
const IMAGE_DIRS: [&str; 4] = ["public/images", "public/img", "assets/images", "assets/img"];
/// Nomi dell'icona del progetto, nell'ordine in cui si provano in ogni cartella.
const PROJECT_ICON_NAMES: [&str; 5] = ["apple-touch-icon.png", "icon.svg", "icon.png", "logo.svg", "logo.png"];

/// Un percorso da provare, relativo alla radice del workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Candidate {
    /// Pagina HTML: si leggono le icone che dichiara.
    Page(String),
    /// File che puo' essere la favicon.
    Icon(String),
}

/// Le cartelle base della ricerca: la radice (`""`) e poi i repository configurati del
/// workspace che hanno un percorso relativo valido (mai `.git` o `.worktrees`), senza doppioni.
pub fn bases(ws: &Workspace) -> Vec<String> {
    let repos: BTreeSet<String> = ws
        .repos
        .keys()
        .filter_map(|repo| normalize_repo(repo).ok().flatten())
        .filter(|repo| rel_path(repo, ws.kind).is_ok())
        .collect();
    std::iter::once(String::new()).chain(repos).collect()
}

/// Tutti i candidati, nell'ordine di priorita' (vedi la documentazione del modulo).
pub fn plan(bases: &[String]) -> Vec<Candidate> {
    let mut plan = Vec::new();
    for base in bases {
        plan.extend(PAGES.iter().map(|page| Candidate::Page(join(base, page))));
        plan.extend(icons_in(base, &ICON_DIRS, &ICON_NAMES));
        plan.extend(TAURI_ICONS.iter().map(|icon| Candidate::Icon(join(base, icon))));
        plan.extend(icons_in(base, &ICON_DIRS, &PROJECT_ICON_NAMES));
        plan.extend(icons_in(base, &IMAGE_DIRS, &PROJECT_ICON_NAMES));
    }
    plan
}

/// I file `names` in ciascuna delle cartelle `dirs` sotto `base`, cartella per cartella.
fn icons_in<'a>(base: &'a str, dirs: &'a [&str], names: &'a [&str]) -> impl Iterator<Item = Candidate> + 'a {
    dirs.iter().flat_map(move |dir| {
        let dir = join(base, dir);
        names.iter().map(move |name| Candidate::Icon(join(&dir, name)))
    })
}

fn join(dir: &str, rel: &str) -> String {
    match (dir.is_empty(), rel.is_empty()) {
        (true, _) => rel.to_string(),
        (false, true) => dir.to_string(),
        (false, false) => format!("{dir}/{rel}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::TargetKind;
    use crate::workspaces::RepoConfig;

    fn workspace(repos: &[&str]) -> Workspace {
        let mut ws = Workspace::new("w".into(), "w".into(), TargetKind::Wsl, "/p".into());
        ws.repos = repos.iter().map(|r| (r.to_string(), RepoConfig::default())).collect();
        ws
    }

    fn rels(plan: &[Candidate]) -> Vec<&str> {
        plan.iter()
            .map(|c| match c {
                Candidate::Page(rel) | Candidate::Icon(rel) => rel.as_str(),
            })
            .collect()
    }

    #[test]
    fn the_root_comes_first_then_the_configured_repos() {
        let ws = workspace(&["web", ".", "apps/api", "./web/", "../out", ".git", "x/.worktrees/t1", "/abs"]);
        assert_eq!(bases(&ws), ["", "apps/api", "web"]);
        assert_eq!(bases(&workspace(&[])), [""]);
    }

    #[test]
    fn pages_come_first_then_favicons_folder_by_folder_then_the_project_icons() {
        let plan = plan(&[String::new()]);
        let rels = rels(&plan);
        let favicons = PAGES.len() + ICON_DIRS.len() * ICON_NAMES.len();
        assert_eq!(
            rels.len(),
            favicons + TAURI_ICONS.len() + (ICON_DIRS.len() + IMAGE_DIRS.len()) * PROJECT_ICON_NAMES.len()
        );
        assert_eq!(
            rels[..5],
            ["index.html", "public/index.html", "public/favicon.svg", "public/favicon.png", "public/favicon.ico"]
        );
        assert_eq!(
            rels[favicons - 3..favicons + 4],
            [
                "favicon.svg",
                "favicon.png",
                "favicon.ico",
                "src-tauri/icons/32x32.png",
                "src-tauri/icons/icon.png",
                "public/apple-touch-icon.png",
                "public/icon.svg",
            ]
        );
        assert_eq!(rels[rels.len() - 2..], ["assets/img/logo.svg", "assets/img/logo.png"]);
        assert!(matches!(&plan[0], Candidate::Page(_)) && matches!(&plan[2], Candidate::Icon(_)));
        assert!(rels.iter().all(|r| rel_path(r, TargetKind::Windows).is_ok()), "{rels:?}");
    }

    #[test]
    fn every_base_gets_the_same_candidates_under_its_folder() {
        let plan = plan(&[String::new(), "apps/web".to_string()]);
        let rels = rels(&plan);
        let half = rels.len() / 2;
        assert_eq!(rels[half], "apps/web/index.html");
        assert!(rels[half..].iter().all(|r| r.starts_with("apps/web/")));
        assert!(rels[..half].iter().all(|r| !r.starts_with("apps/")));
    }
}
