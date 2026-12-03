//! Lettura di un file e sua classificazione per la visualizzazione.

use super::dto::FilesContent;
use super::fs::{FileSystem, RawBody, RawFile};
use super::root::Root;
use super::viewable::is_openable_file;

/// Oltre questa dimensione un file non si legge.
pub const MAX_READ_BYTES: u64 = 1024 * 1024;
/// Byte iniziali in cui si cerca un NUL per riconoscere un file binario.
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// Legge `rel` (gia' validato) sotto la radice e dice se si potra' aprire.
pub fn read_file(fs: &dyn FileSystem, root: &Root, rel: &[&str]) -> Result<FilesContent, String> {
    let file = root.locate(fs, rel)?;
    let openable = is_openable_file(rel, &file);
    Ok(classify(fs.read(&file.path, MAX_READ_BYTES)?, openable))
}

/// Testo, binario o troppo grande. Il testo non UTF-8 si legge comunque, con i
/// byte non validi sostituiti da U+FFFD.
fn classify(file: RawFile, openable: bool) -> FilesContent {
    let RawFile { size, body } = file;
    let (text, binary, too_large) = match body {
        RawBody::TooLarge => (None, false, true),
        RawBody::Bytes(bytes) if bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0) => (None, true, false),
        RawBody::Bytes(bytes) => (Some(String::from_utf8_lossy(&bytes).into_owned()), false, false),
    };
    FilesContent { size, text, binary, too_large, openable }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::testing::FakeFileSystem;
    use crate::platform::TargetKind;

    /// `classify` di un file letto per intero, di un tipo che non si apre.
    fn classify_text(content: &[u8]) -> FilesContent {
        classify(RawFile { size: content.len() as u64, body: RawBody::Bytes(content.to_vec()) }, false)
    }

    #[test]
    fn utf8_text_is_returned_as_is() {
        let c = classify_text("ciao è 日本\n".as_bytes());
        assert_eq!(
            c,
            FilesContent {
                size: 15,
                text: Some("ciao è 日本\n".into()),
                binary: false,
                too_large: false,
                openable: false
            }
        );
    }

    #[test]
    fn an_empty_file_is_empty_text() {
        let c = classify_text(b"");
        assert_eq!((c.size, c.text.as_deref(), c.binary), (0, Some(""), false));
    }

    #[test]
    fn invalid_utf8_is_read_lossily() {
        let c = classify_text(b"caf\xe9 ok");
        assert_eq!(c.text.as_deref(), Some("caf\u{fffd} ok"));
        assert!(!c.binary);
    }

    #[test]
    fn a_nul_in_the_first_bytes_means_binary() {
        let c = classify_text(b"MZ\x00\x01rest");
        assert_eq!(c, FilesContent { size: 8, text: None, binary: true, too_large: false, openable: false });
    }

    #[test]
    fn only_the_first_bytes_are_sniffed() {
        let mut late_nul = vec![b'a'; BINARY_SNIFF_BYTES];
        late_nul.push(0);
        assert!(!classify_text(&late_nul).binary);
        let mut early_nul = vec![b'a'; BINARY_SNIFF_BYTES - 1];
        early_nul.push(0);
        assert!(classify_text(&early_nul).binary);
    }

    #[test]
    fn a_file_over_the_cap_is_too_large_with_its_real_size() {
        let c = classify(RawFile { size: MAX_READ_BYTES + 1, body: RawBody::TooLarge }, false);
        assert_eq!(
            c,
            FilesContent { size: MAX_READ_BYTES + 1, text: None, binary: false, too_large: true, openable: false }
        );
    }

    #[test]
    fn reading_goes_through_the_resolved_path_and_the_cap() {
        let big = vec![b'x'; usize::try_from(MAX_READ_BYTES).unwrap() + 1];
        let fs =
            FakeFileSystem::default().link("/r/lnk", "/r/real.txt").file("/r/real.txt", b"hi").file("/r/big", &big);
        let root = Root { kind: TargetKind::Wsl, dir: "/r".into() };
        assert_eq!(read_file(&fs, &root, &["lnk"]).unwrap().text.as_deref(), Some("hi"));
        assert!(read_file(&fs, &root, &["big"]).unwrap().too_large);
    }

    #[test]
    fn the_content_says_whether_the_file_can_be_opened() {
        let fs = FakeFileSystem::default()
            .file("/r/a.pdf", b"%PDF")
            .file("/r/setup.exe", b"MZ")
            .link("/r/notes.txt", "/r/setup.exe");
        let root = Root { kind: TargetKind::Wsl, dir: "/r".into() };
        assert!(read_file(&fs, &root, &["a.pdf"]).unwrap().openable);
        assert!(!read_file(&fs, &root, &["setup.exe"]).unwrap().openable);
        assert!(!read_file(&fs, &root, &["notes.txt"]).unwrap().openable, "link a un eseguibile");
    }

    #[test]
    fn a_file_behind_a_link_out_of_the_root_is_not_read() {
        let fs = FakeFileSystem::default().link("/r/lnk", "/etc/passwd").file("/etc/passwd", b"root");
        let root = Root { kind: TargetKind::Wsl, dir: "/r".into() };
        assert!(read_file(&fs, &root, &["lnk"]).is_err());
    }
}
