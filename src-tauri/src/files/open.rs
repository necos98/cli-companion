//! Aprire un percorso, o mostrarlo, in Esplora risorse. E' un comando del backend
//! (e non il plugin `opener` dal frontend) per non allargare i permessi della
//! finestra: qui il percorso e' validato e risolto dentro la radice.

use super::dto::FilesOpenAction;
use super::fs::FileSystem;
use super::root::Root;
use super::viewable::is_openable_file;
use crate::platform::Target;
use crate::validate::is_absolute_like;
use crate::workspaces::{open_in_explorer, wsl_unc_path};

/// Risposta a un file che non si puo' aprire.
const NOT_OPENABLE: &str = "questo tipo di file non si apre da qui: mostralo nella cartella";
const VERBATIM_PREFIX: &str = r"\\?\";
const VERBATIM_UNC_PREFIX: &str = r"\\?\UNC\";

/// Cosa lanciare in Esplora risorse.
#[derive(Debug, PartialEq, Eq)]
pub struct OpenRequest {
    /// Percorso nel formato che Windows capisce (lettera di unita' o UNC della distro).
    pub path: String,
    pub action: FilesOpenAction,
}

/// Valida e risolve `rel` (gia' validato) e decide cosa lanciare. Una cartella si apre
/// sempre; un file solo se e' di un tipo visualizzabile (vedi `viewable`), altrimenti si
/// mostra soltanto. Si lancia il percorso reale: e' quello verificato dentro la radice.
pub fn plan_open(
    fs: &dyn FileSystem,
    root: &Root,
    target: &Target,
    rel: &[&str],
    action: FilesOpenAction,
) -> Result<OpenRequest, String> {
    let located = root.locate(fs, rel)?;
    if action == FilesOpenAction::Open && !fs.is_dir(&located.path)? && !is_openable_file(rel, &located) {
        return Err(NOT_OPENABLE.to_string());
    }
    Ok(OpenRequest { path: explorer_path(target, &located.path), action })
}

/// Percorso reale nel formato di Esplora risorse: senza il prefisso `\\?\` su Windows,
/// UNC `\\wsl.localhost\<distro>\...` per una distro.
fn explorer_path(target: &Target, real: &str) -> String {
    match target {
        Target::Windows => strip_verbatim(real),
        Target::Wsl { distro } => wsl_unc_path(distro, real),
    }
}

/// `\\?\C:\x` -> `C:\x`, `\\?\UNC\srv\share` -> `\\srv\share`; altre forme restano com'erano.
fn strip_verbatim(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(VERBATIM_UNC_PREFIX) {
        return format!(r"\\{unc}");
    }
    match path.strip_prefix(VERBATIM_PREFIX) {
        Some(drive_path) if is_absolute_like(drive_path) => drive_path.to_string(),
        _ => path.to_string(),
    }
}

/// Esegue la richiesta. Esplora risorse esce spesso con errore anche se riesce:
/// conta solo che parta.
pub fn launch(request: &OpenRequest) -> Result<(), String> {
    match request.action {
        FilesOpenAction::Open => open_in_explorer(request.path.as_ref()),
        // `reveal_item_in_dir` seleziona l'elemento con le API della shell: nessun argomento da quotare.
        FilesOpenAction::Reveal => tauri_plugin_opener::reveal_item_in_dir(&request.path)
            .map_err(|e| format!("impossibile mostrare il percorso in Esplora risorse: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::testing::FakeFileSystem;
    use crate::platform::TargetKind;
    use FilesOpenAction::{Open, Reveal};

    #[test]
    fn verbatim_prefixes_are_stripped_for_explorer() {
        assert_eq!(strip_verbatim(r"\\?\C:\proj\a b.txt"), r"C:\proj\a b.txt");
        assert_eq!(strip_verbatim(r"\\?\UNC\srv\share\x"), r"\\srv\share\x");
        assert_eq!(strip_verbatim(r"C:\plain"), r"C:\plain");
        assert_eq!(strip_verbatim(r"\\?\Volume{1234}\x"), r"\\?\Volume{1234}\x");
    }

    #[test]
    fn a_distro_path_becomes_a_wsl_unc_path() {
        let wsl = Target::Wsl { distro: "Ubuntu".into() };
        assert_eq!(explorer_path(&wsl, "/home/me/proj/a b.txt"), r"\\wsl.localhost\Ubuntu\home\me\proj\a b.txt");
        assert_eq!(explorer_path(&Target::Windows, r"\\?\C:\p\a.txt"), r"C:\p\a.txt");
    }

    fn windows_root() -> Root {
        Root { kind: TargetKind::Windows, dir: r"C:\p".into() }
    }

    #[test]
    #[cfg(windows)] // fixture con path Windows (C:\) e std::path
    fn reveal_and_open_target_the_real_path() {
        let fs = FakeFileSystem::default().link(r"C:\p\lnk", r"C:\p\real");
        let request = plan_open(&fs, &windows_root(), &Target::Windows, &["lnk", "a.txt"], Reveal).unwrap();
        assert_eq!(request, OpenRequest { path: r"C:\p\real\a.txt".into(), action: Reveal });
    }

    #[test]
    #[cfg(windows)] // fixture con path Windows (C:\) e std::path
    fn a_viewable_file_opens() {
        let fs = FakeFileSystem::default();
        let request = plan_open(&fs, &windows_root(), &Target::Windows, &["docs", "a.pdf"], Open).unwrap();
        assert_eq!(request, OpenRequest { path: r"C:\p\docs\a.pdf".into(), action: Open });
    }

    #[test]
    #[cfg(windows)] // fixture con path Windows (C:\) e std::path
    fn executable_or_installable_files_are_never_opened() {
        let fs = FakeFileSystem::default();
        for name in ["setup.exe", "help.chm", "update.msu", "app.msix", "disk.iso", "a.settingcontent-ms", "a.exe."] {
            let err = plan_open(&fs, &windows_root(), &Target::Windows, &[name], Open).unwrap_err();
            assert_eq!(err, NOT_OPENABLE, "{name}");
        }
    }

    #[test]
    fn an_executable_can_be_revealed_but_not_opened() {
        let fs = FakeFileSystem::default();
        let wsl = Target::Wsl { distro: "Ubuntu".into() };
        let root = Root { kind: TargetKind::Wsl, dir: "/p".into() };
        assert!(plan_open(&fs, &root, &wsl, &["tools", "setup.exe"], Open).is_err());
        let reveal = plan_open(&fs, &root, &wsl, &["tools", "setup.exe"], Reveal).unwrap();
        assert_eq!(reveal.path, r"\\wsl.localhost\Ubuntu\p\tools\setup.exe");
    }

    #[test]
    fn a_link_to_an_executable_is_not_opened_either() {
        let fs = FakeFileSystem::default().link(r"C:\p\notes.txt", r"C:\p\bin\setup.exe");
        assert!(plan_open(&fs, &windows_root(), &Target::Windows, &["notes.txt"], Open).is_err());
        let fs = FakeFileSystem::default().link(r"C:\p\setup.exe", r"C:\p\notes.txt");
        assert!(plan_open(&fs, &windows_root(), &Target::Windows, &["setup.exe"], Open).is_err());
    }

    #[test]
    #[cfg(windows)] // fixture con path Windows (C:\) e std::path
    fn a_folder_with_an_executable_looking_name_opens() {
        let fs = FakeFileSystem::default().dir(r"C:\p\bundle.js", Vec::new());
        assert!(plan_open(&fs, &windows_root(), &Target::Windows, &["bundle.js"], Open).is_ok());
    }

    #[test]
    fn a_path_outside_the_root_is_never_opened() {
        let fs = FakeFileSystem::default().link(r"C:\p\out", r"C:\Windows");
        for action in [Open, Reveal] {
            assert!(plan_open(&fs, &windows_root(), &Target::Windows, &["out", "notepad.txt"], action).is_err());
        }
    }
}
