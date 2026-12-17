//! La scelta della favicon fra i candidati: il primo, in ordine di priorita', che
//! e' un'immagine riconosciuta. Puro: i file arrivano da una `IconSource`.

use super::candidates::Candidate;
use super::html::{icon_hrefs, resolve_href};
use super::image::{sniff, ImageKind};

/// Da dove si leggono i file dei candidati.
pub trait IconSource {
    /// Il contenuto di `rel` (relativo alla radice del workspace), se e' un file
    /// regolare dentro la radice (symlink compresi) che non supera `MAX_ICON_BYTES`.
    /// `None` per tutto il resto: mancante, troppo grande, illeggibile o fuori dalla radice.
    fn read(&self, rel: &str) -> Option<Vec<u8>>;
}

/// La favicon trovata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Percorso del file, relativo alla radice del workspace.
    pub source: String,
    pub kind: ImageKind,
    pub bytes: Vec<u8>,
}

/// La prima favicon di `plan` (vedi `candidates::plan`) che `source` puo' leggere.
pub fn search(source: &dyn IconSource, plan: &[Candidate]) -> Option<Found> {
    plan.iter().find_map(|candidate| match candidate {
        Candidate::Page(page) => page_icon(source, page),
        Candidate::Icon(rel) => image_at(source, rel),
    })
}

/// La prima icona dichiarata dalla pagina `page` che e' un'immagine del progetto.
fn page_icon(source: &dyn IconSource, page: &str) -> Option<Found> {
    let html = source.read(page)?;
    let html = String::from_utf8_lossy(&html);
    icon_hrefs(&html).iter().filter_map(|href| resolve_href(page, href)).find_map(|rel| image_at(source, &rel))
}

fn image_at(source: &dyn IconSource, rel: &str) -> Option<Found> {
    let bytes = source.read(rel)?;
    let kind = sniff(&bytes)?;
    Some(Found { source: rel.to_string(), kind, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::favicon::candidates::plan;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const ICO: &[u8] = b"\x00\x00\x01\x00\x01\x00\x10\x10";
    const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";

    /// Sorgente in memoria che ricorda i percorsi letti.
    #[derive(Default)]
    struct Files {
        files: HashMap<String, Vec<u8>>,
        read: RefCell<Vec<String>>,
    }

    impl Files {
        fn with(mut self, rel: &str, content: &[u8]) -> Self {
            self.files.insert(rel.to_string(), content.to_vec());
            self
        }
    }

    impl IconSource for Files {
        fn read(&self, rel: &str) -> Option<Vec<u8>> {
            self.read.borrow_mut().push(rel.to_string());
            self.files.get(rel).cloned()
        }
    }

    fn root_plan() -> Vec<Candidate> {
        plan(&[String::new()])
    }

    #[test]
    fn the_icon_declared_by_the_page_wins_over_the_conventional_files() {
        let files = Files::default()
            .with("index.html", br#"<link rel="icon" href="img/brand.svg">"#)
            .with("img/brand.svg", SVG)
            .with("public/favicon.ico", ICO);
        let found = search(&files, &root_plan()).unwrap();
        assert_eq!((found.source.as_str(), found.kind), ("img/brand.svg", ImageKind::Svg));
    }

    #[test]
    fn the_href_of_public_index_is_resolved_under_public() {
        let files = Files::default()
            .with("public/index.html", br#"<link rel="shortcut icon" href="./icons/i.png?v=2">"#)
            .with("public/icons/i.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "public/icons/i.png");
    }

    #[test]
    fn conventional_files_follow_the_documented_priority() {
        let files =
            Files::default().with("favicon.ico", ICO).with("src/favicon.png", PNG).with("static/favicon.svg", SVG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "static/favicon.svg");
        let files = Files::default().with("favicon.ico", ICO).with("src-tauri/icons/32x32.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "favicon.ico");
        let files = Files::default().with("src-tauri/icons/icon.png", PNG).with("src-tauri/icons/32x32.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "src-tauri/icons/32x32.png");
    }

    #[test]
    fn without_a_favicon_the_project_icon_is_used() {
        let files = Files::default().with("public/img/logo.png", PNG).with("favicon.ico", ICO);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "favicon.ico");
        let files = Files::default().with("public/img/logo.png", PNG).with("assets/icon.svg", SVG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "assets/icon.svg");
        let files = Files::default().with("public/img/logo.png", PNG).with("src-tauri/icons/icon.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "src-tauri/icons/icon.png");
        let files = Files::default().with("public/img/logo.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "public/img/logo.png");
    }

    #[test]
    fn the_root_wins_over_the_repos_and_a_repo_is_searched_when_the_root_has_nothing() {
        let bases = [String::new(), "apps/web".to_string()];
        let files = Files::default().with("apps/web/public/favicon.ico", ICO).with("src-tauri/icons/icon.png", PNG);
        assert_eq!(search(&files, &plan(&bases)).unwrap().source, "src-tauri/icons/icon.png");
        let files = Files::default()
            .with("apps/web/index.html", b"<link rel=icon href=logo.png>")
            .with("apps/web/logo.png", PNG);
        assert_eq!(search(&files, &plan(&bases)).unwrap().source, "apps/web/logo.png");
    }

    #[test]
    fn a_file_that_is_not_an_image_is_skipped() {
        let files = Files::default()
            .with("index.html", b"<link rel=icon href=fake.png><link rel=icon href=real.gif>")
            .with("fake.png", b"<html>not an image</html>")
            .with("real.gif", b"GIF89a\x01\0\x01\0")
            .with("public/favicon.svg", b"<!DOCTYPE html><svg/>")
            .with("public/favicon.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "real.gif");
        let files =
            Files::default().with("public/favicon.svg", b"<!DOCTYPE html><svg/>").with("public/favicon.png", PNG);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "public/favicon.png");
    }

    #[test]
    fn hrefs_that_leave_the_project_or_go_to_the_network_are_never_read() {
        let page = br#"<link rel=icon href="../outside.png"><link rel=icon href="https://x.example/i.png">
            <link rel=icon href="/abs.png"><link rel=icon href="//cdn/i.png"><link rel=icon href="C:/i.png">"#;
        let files = Files::default().with("index.html", page).with("favicon.ico", ICO);
        assert_eq!(search(&files, &root_plan()).unwrap().source, "favicon.ico");
        let read = files.read.borrow();
        assert!(read.iter().all(|r| !r.contains("..") && !r.contains(':') && !r.starts_with('/')), "{read:?}");
    }

    #[test]
    fn nothing_found_means_none_after_every_candidate() {
        let files = Files::default().with("index.html", b"<p>no icons</p>");
        assert_eq!(search(&files, &root_plan()), None);
        assert_eq!(files.read.borrow().len(), root_plan().len());
    }

    #[test]
    fn the_search_stops_at_the_first_image() {
        let files = Files::default().with("public/favicon.svg", SVG);
        search(&files, &root_plan()).unwrap();
        assert_eq!(*files.read.borrow(), ["index.html", "public/index.html", "public/favicon.svg"]);
    }
}
