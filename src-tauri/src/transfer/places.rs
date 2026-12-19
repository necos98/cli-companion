//! Le cartelle di un altro PC riportate a quelle di questo: cambio della radice, dell'unita' e della
//! distro, sui confini delle cartelle. Solo testo: non legge il disco.

use crate::platform::{
    folder_key, is_inside_folder, is_valid_distro_name, is_windows_style_path, separator_of, TargetKind,
};
use crate::validate::reaches_service_folder;
use crate::workspaces::Workspace;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

const MAX_PATH_CHARS: usize = 4096;

/// Una cartella nel suo ambiente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "TransferPlace")]
pub struct Place {
    pub kind: TargetKind,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub distro: Option<String>,
}

/// Tutto cio' che stava in `from` qui sta in `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "TransferRootMapping")]
pub struct RootMapping {
    pub from: Place,
    pub to: Place,
}

impl Place {
    pub(super) fn local(path: String) -> Self {
        Self { kind: TargetKind::Windows, path, distro: None }
    }

    pub(super) fn of(ws: &Workspace) -> Self {
        Self { kind: ws.kind, path: ws.path.clone(), distro: ws.distro.clone() }
    }

    pub(super) fn apply_to(self, ws: &mut Workspace) {
        if ws.kind != self.kind {
            ws.shell = None;
        }
        ws.kind = self.kind;
        ws.path = self.path;
        ws.distro = self.distro;
    }

    /// La cartella di un progetto: `well_formed` e mai dentro una cartella di servizio, dove cio' che si clona
    /// diventerebbe la configurazione di Git di un'altra cartella.
    pub(super) fn checked(self) -> Result<Self, String> {
        let place = self.well_formed()?;
        if reaches_service_folder(&place.path) {
            return Err("un progetto non può stare in una cartella di servizio (.git o .worktrees)".to_string());
        }
        Ok(place)
    }

    /// La cartella in una forma che non possa indicarne un'altra: assoluta, senza `.` ne' `..`,
    /// senza percorsi di dispositivo ne' flussi alternativi di Windows.
    pub(super) fn well_formed(mut self) -> Result<Self, String> {
        self.path = self.path.trim().to_string();
        let path = self.path.as_str();
        let invalid = || "cartella non valida".to_string();
        if path.chars().count() > MAX_PATH_CHARS || path.chars().any(char::is_control) {
            return Err(invalid());
        }
        let windows = is_windows_style_path(path);
        let absolute = if windows { path.starts_with("\\\\") || is_rooted_drive(path) } else { path.starts_with('/') };
        let traversal = components(path).iter().any(|c| *c == "." || *c == "..");
        let after_drive = if path.starts_with("\\\\") { path } else { path.get(2..).unwrap_or_default() };
        let bad_windows = windows && after_drive.contains([':', '?', '*', '<', '>', '|', '"']);
        if !absolute || traversal || bad_windows {
            return Err(invalid());
        }
        self.distro = match self.kind {
            TargetKind::Windows => None,
            TargetKind::Wsl if windows => return Err(invalid()),
            TargetKind::Wsl => {
                let distro = self.distro.filter(|d| !d.trim().is_empty() && is_valid_distro_name(d));
                Some(distro.ok_or("distro WSL mancante o non valida")?)
            }
        };
        Ok(self)
    }

    /// Cio' che identifica la cartella, comunque sia scritta.
    pub(super) fn key(&self) -> (TargetKind, Option<String>, String) {
        (self.kind, self.distro.clone(), folder_key(&self.path))
    }

    /// La cartella sta in `root`, o e' `root`.
    fn is_under(&self, root: &Place) -> bool {
        let (key, parent) = (folder_key(&self.path), folder_key(&root.path));
        self.kind == root.kind && self.distro == root.distro && (key == parent || is_inside_folder(&key, &parent))
    }

    /// La cartella che la contiene; `None` per la radice di un'unita'.
    fn parent(&self) -> Option<Place> {
        let mut parts = components(&self.path);
        parts.pop()?;
        let path = match separator_of(&self.path) {
            '/' => format!("/{}", parts.join("/")),
            _ if self.path.starts_with("\\\\") => format!("\\\\{}", parts.join("\\")),
            _ if parts.len() == 1 => format!("{}\\", parts[0]),
            _ => parts.join("\\"),
        };
        (!parts.is_empty() || path == "/").then(|| Place { path, ..self.clone() })
    }

    fn is_drive_root(&self) -> bool {
        components(&self.path).len() <= 1
    }
}

/// `C:\` o `C:/`, non `C:cartella`, che dipende dalla cartella corrente di quell'unita'.
fn is_rooted_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [_, b':'] | [_, b':', b'\\' | b'/', ..])
}

fn components(path: &str) -> Vec<&str> {
    let windows = is_windows_style_path(path);
    path.split(|c| c == '/' || (windows && c == '\\')).filter(|c| !c.is_empty()).collect()
}

/// La cartella con la radice cambiata: vale la piu' specifica fra quelle che la contengono.
pub(super) fn remap(place: &Place, mappings: &[RootMapping]) -> Place {
    let closest = mappings.iter().filter(|m| place.is_under(&m.from)).max_by_key(|m| components(&m.from.path).len());
    let Some(RootMapping { from, to }) = closest else { return place.clone() };
    let rest = &components(&place.path)[components(&from.path).len()..];
    let separator = separator_of(&to.path);
    let mut path = to.path.trim_end_matches(['/', '\\']).to_string();
    for part in rest {
        path.push(separator);
        path.push_str(part);
    }
    if path.is_empty() || path.ends_with(':') {
        path.push(separator);
    }
    Place { kind: to.kind, path, distro: to.distro.clone() }
}

/// Le radici da proporre per il cambio in blocco: le cartelle che contengono i progetti, senza quelle
/// gia' comprese in un'altra (tranne che in un'intera unita').
pub(super) fn roots<'a>(places: impl Iterator<Item = &'a Place>) -> Vec<Place> {
    let mut parents: Vec<Place> = Vec::new();
    for parent in places.filter_map(Place::parent) {
        if !parents.iter().any(|p| p.key() == parent.key()) {
            parents.push(parent);
        }
    }
    let covered =
        |place: &Place| parents.iter().any(|p| !p.is_drive_root() && p.key() != place.key() && place.is_under(p));
    let mut roots: Vec<Place> = parents.iter().filter(|p| !covered(p)).cloned().collect();
    roots.sort_by_key(|p| (p.distro.clone(), folder_key(&p.path)));
    roots
}

/// Cio' che questo PC puo' offrire a un workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Host {
    pub windows: bool,
    pub distros: Vec<String>,
}

impl Host {
    pub(super) fn current() -> Self {
        let distros = crate::wsl::installed_distros().unwrap_or_else(|e| {
            log::info!("distro WSL non elencate: {e}");
            Vec::new()
        });
        Self { windows: cfg!(windows), distros }
    }

    /// Perche' la cartella non puo' esistere qui, se non puo'.
    pub(super) fn refusal(&self, place: &Place) -> Option<String> {
        match place.kind {
            TargetKind::Wsl if !self.windows => Some("WSL c'è solo su Windows".to_string()),
            TargetKind::Wsl => {
                let distro = place.distro.as_deref().unwrap_or_default();
                let missing = !self.distros.iter().any(|d| d == distro);
                missing.then(|| format!("la distro WSL “{distro}” non è installata"))
            }
            TargetKind::Windows if is_windows_style_path(&place.path) != self.windows => {
                Some("è una cartella di un altro sistema operativo".to_string())
            }
            TargetKind::Windows => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wsl(distro: &str, path: &str) -> Place {
        Place { kind: TargetKind::Wsl, path: path.into(), distro: Some(distro.into()) }
    }

    fn local(path: &str) -> Place {
        Place::local(path.into())
    }

    fn mapping(from: Place, to: Place) -> RootMapping {
        RootMapping { from, to }
    }

    #[test]
    fn the_root_the_drive_and_the_distro_can_change() {
        for (place, from, to, expected) in [
            (local("C:\\Projects\\Sito"), local("c:/projects/"), local("D:\\Lavoro"), local("D:\\Lavoro\\Sito")),
            (local("C:\\Projects"), local("C:\\Projects"), local("D:\\Lavoro"), local("D:\\Lavoro")),
            (local("Y:\\a\\b"), local("Y:\\"), local("Z:\\"), local("Z:\\a\\b")),
            (local("C:\\p\\a"), local("C:\\p"), local("/home/u/p"), local("/home/u/p/a")),
            (wsl("Ubuntu", "/home/u/a"), wsl("Ubuntu", "/home/u"), wsl("Debian", "/srv"), wsl("Debian", "/srv/a")),
            (wsl("Ubuntu", "/a"), wsl("Ubuntu", "/"), wsl("Debian", "/"), wsl("Debian", "/a")),
            (local("C:\\p\\a"), local("C:\\p"), wsl("Ubuntu", "/srv"), wsl("Ubuntu", "/srv/a")),
        ] {
            assert_eq!(remap(&place, &[mapping(from, to)]), expected);
        }
    }

    #[test]
    fn only_whole_folders_match_and_the_closest_root_wins() {
        let place = local("C:\\Projects-old\\a");
        assert_eq!(remap(&place, &[mapping(local("C:\\Projects"), local("D:\\x"))]), place);
        let wide = mapping(local("C:\\Projects"), local("D:\\x"));
        let narrow = mapping(local("C:\\Projects\\Clienti"), local("E:\\y"));
        assert_eq!(remap(&local("C:\\Projects\\Clienti\\a"), &[wide, narrow]), local("E:\\y\\a"));
        let other_distro = mapping(wsl("Debian", "/home"), wsl("Debian", "/srv"));
        assert_eq!(remap(&wsl("Ubuntu", "/home/a"), &[other_distro]), wsl("Ubuntu", "/home/a"));
    }

    #[test]
    fn the_suggested_roots_are_the_folders_that_contain_the_projects() {
        let places = [
            local("C:\\Projects\\a"),
            local("C:\\projects\\b"),
            local("C:\\Projects\\Clienti\\c"),
            local("C:\\solo"),
            local("\\\\server\\share\\d"),
            wsl("Ubuntu", "/home/u/e"),
        ];
        let found: Vec<String> = roots(places.iter()).into_iter().map(|p| p.path).collect();
        assert_eq!(found, ["\\\\server\\share", "C:\\", "C:\\Projects", "/home/u"]);
    }

    #[test]
    fn places_that_could_point_elsewhere_are_refused() {
        for bad in [
            "",
            "relativa",
            "C:relativa",
            "C:\\a\\..\\b",
            "C:/a/../b",
            "/a/../b",
            "\\\\?\\C:\\a",
            "\\\\.\\pipe\\x",
            "C:\\a:flusso",
            "C:\\a\nb",
        ] {
            assert!(local(bad).checked().is_err(), "{bad:?}");
        }
        assert!(wsl("", "/a").checked().is_err() && wsl("../x", "/a").checked().is_err());
        assert!(wsl("Ubuntu", "C:\\a").checked().is_err());
        for good in ["C:\\a", "C:/a", "Y:\\", "\\\\server\\share\\a", "/home/u/a b"] {
            assert!(local(good).checked().is_ok(), "{good}");
        }
    }

    #[test]
    fn a_project_is_never_in_a_service_folder() {
        for bad in
            [local("C:\\p\\.git"), local("C:/p/.GIT./x"), local("C:\\p\\git~1"), wsl("Ubuntu", "/p/.worktrees/x")]
        {
            assert!(bad.clone().well_formed().is_ok() && bad.clone().checked().is_err(), "{bad:?}");
        }
        for good in [local("C:\\p\\.github"), local("C:\\p\\app.git"), wsl("Ubuntu", "/p/gitlab")] {
            assert!(good.clone().checked().is_ok(), "{good:?}");
        }
    }

    #[test]
    fn a_place_of_another_system_cannot_exist_here() {
        let windows = Host { windows: true, distros: vec!["Ubuntu".into()] };
        let linux = Host { windows: false, distros: Vec::new() };
        assert!(windows.refusal(&local("C:\\a")).is_none() && windows.refusal(&wsl("Ubuntu", "/a")).is_none());
        assert!(windows.refusal(&local("/a")).is_some() && windows.refusal(&wsl("Debian", "/a")).is_some());
        assert!(linux.refusal(&local("/a")).is_none() && linux.refusal(&local("C:\\a")).is_some());
    }
}
