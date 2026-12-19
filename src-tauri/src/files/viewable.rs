//! Quali file si aprono con l'applicazione predefinita del sistema.
//!
//! E' un'allowlist, sicura per costruzione: `files_open` passa il file al gestore
//! predefinito di Windows (`explorer.exe <file>`), che per moltissimi tipi esegue o
//! installa codice (programmi, script, pacchetti, immagini disco, collegamenti, guide
//! compilate...). Un elenco di tipi vietati resta sempre incompleto; qui si apre solo
//! cio' che si guarda: testo semplice, immagini raster, PDF, documenti d'ufficio senza
//! macro, audio e video. Restano fuori anche HTML, SVG e XML (il browser ne esegue gli
//! script) e i sorgenti (`.js`, `.py`... il gestore predefinito puo' eseguirli): la tab
//! ne mostra gia' l'anteprima. Tutto il resto si puo' solo mostrare nella cartella.

use super::root::Located;
use crate::validate::WINDOWS_IGNORED_TAIL;

/// Estensioni dei file che si possono aprire, in minuscolo, nell'ordine: testo e dati,
/// immagini raster, documenti (formati senza macro), audio e video.
const VIEWABLE_EXTENSIONS: [&str; 40] = [
    "txt", "md", "markdown", "log", "csv", "tsv", "json", "yaml", "yml", "toml", "png", "jpg", "jpeg", "gif", "bmp",
    "webp", "ico", "tif", "tiff", "avif", "heic", "pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "mp3", "wav",
    "ogg", "flac", "m4a", "mp4", "m4v", "webm", "mov", "mkv", "avi", "wmv",
];

/// Il nome ha un'estensione visualizzabile? Windows ignora punti e spazi finali
/// (`a.exe.` e' `a.exe`) e le maiuscole.
pub fn is_viewable_name(name: &str) -> bool {
    let name = name.trim_end_matches(WINDOWS_IGNORED_TAIL);
    name.rsplit_once('.').is_some_and(|(_, ext)| VIEWABLE_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Il file chiesto come `requested` e risolto in `located` si puo' aprire? Contano sia
/// il nome chiesto sia quello del file reale: un link `notes.txt -> setup.exe` lancerebbe
/// l'eseguibile, un link `setup.exe -> notes.txt` verrebbe lanciato come eseguibile.
pub fn is_openable_file(requested: &[&str], located: &Located) -> bool {
    match (requested.last(), located.rel.last()) {
        (Some(asked), Some(real)) => is_viewable_name(asked) && is_viewable_name(real),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn located(real: &str) -> Located {
        Located { path: format!("/r/{real}"), rel: real.split('/').map(String::from).collect() }
    }

    #[test]
    fn documents_images_and_media_are_viewable_whatever_the_case() {
        for name in
            ["readme.md", "a.TXT", "data.json", "photo.JPeG", "doc.pdf", "sheet.xlsx", "clip.mp4", "a.b.png", ".csv"]
        {
            assert!(is_viewable_name(name), "{name}");
        }
    }

    #[test]
    fn executables_installers_and_scripts_are_not_viewable() {
        let names = [
            "setup.exe",
            "run.bat",
            "a.cmd",
            "x.ps1",
            "m.vbs",
            "s.js",
            "a.lnk",
            "a.jar",
            "run.sh",
            "a.reg",
            "a.msi",
            "a.msu",
            "a.msp",
            "help.chm",
            "app.appx",
            "app.msix",
            "app.appxbundle",
            "app.msixbundle",
            "a.appinstaller",
            "a.diagcab",
            "a.ws",
            "a.wsc",
            "a.sct",
            "a.pyz",
            "a.pyzw",
            "a.py",
            "a.settingcontent-ms",
            "a.xll",
            "disk.iso",
            "disk.img",
            "disk.vhd",
            "disk.vhdx",
            "a.library-ms",
            "a.search-ms",
            "a.xbap",
            "a.hta",
            "a.scr",
            "a.cpl",
            "a.url",
            "a.application",
            "a.appref-ms",
        ];
        for name in names {
            assert!(!is_viewable_name(name), "{name}");
        }
    }

    #[test]
    fn active_web_content_and_macro_documents_are_not_viewable() {
        for name in ["a.html", "a.htm", "a.svg", "a.xml", "a.docm", "a.xlsm", "a.pptm", "a.doc", "a.rtf"] {
            assert!(!is_viewable_name(name), "{name}");
        }
    }

    #[test]
    fn names_without_a_viewable_extension_are_not_viewable() {
        for name in ["Makefile", "LICENSE", "txt", "png", "", ".", "a.", "a.png.exe"] {
            assert!(!is_viewable_name(name), "{name:?}");
        }
    }

    #[test]
    fn windows_tricks_do_not_make_an_executable_viewable() {
        for name in ["a.exe.", "a.exe ", "a.exe. .", "a.png.exe.", "a.txt.lnk "] {
            assert!(!is_viewable_name(name), "{name:?}");
        }
        assert!(is_viewable_name("a.png. ."), "Windows apre a.png");
    }

    #[test]
    fn both_the_requested_and_the_real_name_must_be_viewable() {
        assert!(is_openable_file(&["docs", "a.pdf"], &located("docs/a.pdf")));
        assert!(!is_openable_file(&["notes.txt"], &located("bin/setup.exe")), "link a un eseguibile");
        assert!(!is_openable_file(&["setup.exe"], &located("notes.txt")), "eseguibile che punta a un testo");
        assert!(!is_openable_file(&[], &located("a.txt")));
        assert!(!is_openable_file(&["a.txt"], &Located { path: "/r".into(), rel: Vec::new() }));
    }
}
