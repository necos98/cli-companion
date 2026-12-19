//! `FileSystem` del disco locale (workspace Windows, o host Linux) con `std::fs`.

use super::content::MAX_READ_BYTES;
use super::dto::FilesEntryKind;
use super::fs::{FileSystem, RawBody, RawEntry, RawFile, RawListing, WriteDone, WriteMode};
use super::text::content_hash;
use crate::store::write_atomic_bytes;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;

pub struct LocalFileSystem;

impl FileSystem for LocalFileSystem {
    fn canonicalize(&self, root: &str, target: &str) -> Result<(String, String), String> {
        let real = |path: &str| {
            fs::canonicalize(path).map(|p| p.to_string_lossy().into_owned()).map_err(|e| format!("{path}: {e}"))
        };
        Ok((real(root)?, real(target)?))
    }

    fn has_unresolved_link(&self, real: &str) -> Result<bool, String> {
        for path in Path::new(real).ancestors() {
            let found = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if found.file_type().is_symlink() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn is_dir(&self, path: &str) -> Result<bool, String> {
        fs::metadata(path).map(|m| m.is_dir()).map_err(|e| format!("{path}: {e}"))
    }

    fn list_dir(&self, dir: &str) -> Result<RawListing, String> {
        let io = |e: std::io::Error| format!("{dir}: {e}");
        let mut entries = Vec::new();
        for entry in fs::read_dir(dir).map_err(io)? {
            let entry = entry.map_err(io)?;
            let file_type = entry.file_type().map_err(io)?;
            // `file_type` non segue i link: un symlink (o una junction) e' sempre `Symlink`.
            let (kind, size) = if file_type.is_symlink() {
                (FilesEntryKind::Symlink, 0)
            } else if file_type.is_dir() {
                (FilesEntryKind::Dir, 0)
            } else if file_type.is_file() {
                (FilesEntryKind::File, entry.metadata().map_err(io)?.len())
            } else {
                continue;
            };
            entries.push(RawEntry { name: entry.file_name().to_string_lossy().into_owned(), kind, size });
        }
        Ok(RawListing { entries, truncated: false })
    }

    fn read(&self, path: &str, max_bytes: u64) -> Result<RawFile, String> {
        let io = |e: std::io::Error| format!("{path}: {e}");
        let meta = fs::metadata(path).map_err(io)?;
        if !meta.is_file() {
            return Err(format!("{path}: non e' un file"));
        }
        let size = meta.len();
        if size > max_bytes {
            return Ok(RawFile { size, body: RawBody::TooLarge });
        }
        let mut bytes = Vec::new();
        // `take`: se il file cresce fra la `metadata` e la lettura non si supera comunque il tetto.
        File::open(path).map_err(io)?.take(max_bytes).read_to_end(&mut bytes).map_err(io)?;
        Ok(RawFile { size, body: RawBody::Bytes(bytes) })
    }

    fn exists(&self, path: &str) -> Result<bool, String> {
        match fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("{path}: {e}")),
        }
    }

    fn write(&self, path: &str, bytes: &[u8], mode: WriteMode) -> Result<WriteDone, String> {
        let io = |e: std::io::Error| format!("{path}: {e}");
        let unchanged = match mode {
            WriteMode::Create => !self.exists(path)?,
            WriteMode::Replace { expected_hash } => current_hash(path).map_err(io)?.as_deref() == Some(expected_hash),
        };
        if !unchanged {
            return Ok(WriteDone::Changed);
        }
        write_atomic_bytes(Path::new(path), bytes).map_err(io)?;
        Ok(WriteDone::Written)
    }
}

/// Impronta del file (`None` se non c'e' piu'). Si legge al piu' un byte oltre il tetto:
/// un file cresciuto oltre non puo' avere l'impronta di uno che ci stava.
fn current_hash(path: &str) -> std::io::Result<Option<String>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(MAX_READ_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(Some(content_hash(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::testing::{dir_link, TempDir};

    fn path(dir: &TempDir, rel: &str) -> String {
        dir.path().join(rel).to_string_lossy().into_owned()
    }

    #[test]
    fn lists_files_with_size_and_folders_without() {
        let dir = TempDir::new("local-list");
        dir.write("a.txt", b"hello");
        dir.write("sub/b.txt", b"x");
        let listing = LocalFileSystem.list_dir(&path(&dir, "")).unwrap();
        let mut entries = listing.entries;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(
            entries,
            [
                RawEntry { name: "a.txt".into(), kind: FilesEntryKind::File, size: 5 },
                RawEntry { name: "sub".into(), kind: FilesEntryKind::Dir, size: 0 },
            ]
        );
        assert!(!listing.truncated);
    }

    #[test]
    fn listing_a_file_or_a_missing_folder_fails() {
        let dir = TempDir::new("local-list-bad");
        dir.write("a.txt", b"x");
        assert!(LocalFileSystem.list_dir(&path(&dir, "a.txt")).is_err());
        assert!(LocalFileSystem.list_dir(&path(&dir, "missing")).is_err());
    }

    #[test]
    fn reads_up_to_the_cap_and_refuses_beyond_it() {
        let dir = TempDir::new("local-read");
        dir.write("f.txt", b"12345");
        let file = path(&dir, "f.txt");
        assert_eq!(
            LocalFileSystem.read(&file, 5).unwrap(),
            RawFile { size: 5, body: RawBody::Bytes(b"12345".to_vec()) }
        );
        assert_eq!(LocalFileSystem.read(&file, 4).unwrap(), RawFile { size: 5, body: RawBody::TooLarge });
    }

    #[test]
    fn reading_a_folder_or_a_missing_file_fails() {
        let dir = TempDir::new("local-read-bad");
        assert!(LocalFileSystem.read(&path(&dir, ""), 10).is_err());
        assert!(LocalFileSystem.read(&path(&dir, "nope"), 10).is_err());
    }

    #[test]
    fn replace_writes_only_over_the_expected_content() {
        let dir = TempDir::new("local-write");
        dir.write("a.txt", b"one");
        let file = path(&dir, "a.txt");
        let (old, one) = (content_hash(b"old"), content_hash(b"one"));
        let stale = WriteMode::Replace { expected_hash: &old };
        assert_eq!(LocalFileSystem.write(&file, b"two", stale).unwrap(), WriteDone::Changed);
        assert_eq!(fs::read(&file).unwrap(), b"one", "nulla scritto");
        let fresh = WriteMode::Replace { expected_hash: &one };
        assert_eq!(LocalFileSystem.write(&file, b"two", fresh).unwrap(), WriteDone::Written);
        assert_eq!(fs::read(&file).unwrap(), b"two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "nessun temporaneo rimasto");
        let gone = path(&dir, "gone.txt");
        assert_eq!(LocalFileSystem.write(&gone, b"x", fresh).unwrap(), WriteDone::Changed, "cancellato");
        assert!(!LocalFileSystem.exists(&gone).unwrap());
    }

    #[test]
    fn create_never_overwrites() {
        let dir = TempDir::new("local-create");
        dir.write("a.txt", b"one");
        let new = path(&dir, "b.txt");
        assert_eq!(LocalFileSystem.write(&new, b"new", WriteMode::Create).unwrap(), WriteDone::Written);
        assert_eq!(fs::read(&new).unwrap(), b"new");
        let taken = path(&dir, "a.txt");
        assert_eq!(LocalFileSystem.write(&taken, b"x", WriteMode::Create).unwrap(), WriteDone::Changed);
        assert_eq!(fs::read(&taken).unwrap(), b"one");
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_exists_and_is_never_created_over() {
        let dir = TempDir::new("local-dangling");
        let link = path(&dir, "lnk");
        std::os::unix::fs::symlink("/nonexistent/target", &link).unwrap();
        assert!(LocalFileSystem.exists(&link).unwrap());
        assert_eq!(LocalFileSystem.write(&link, b"x", WriteMode::Create).unwrap(), WriteDone::Changed);
    }

    #[test]
    fn a_link_left_in_a_path_is_found_at_any_level() {
        let dir = TempDir::new("local-unresolved");
        dir.write("real/sub/a.txt", b"x");
        dir_link(&dir.path().join("real"), &dir.path().join("lnk"));
        let (linked, real) = (path(&dir, "lnk/sub"), path(&dir, "real/sub"));
        let (resolved, _) = LocalFileSystem.canonicalize(&linked, &real).unwrap();
        assert!(LocalFileSystem.has_unresolved_link(&linked).unwrap());
        assert!(!LocalFileSystem.has_unresolved_link(&resolved).unwrap());
    }

    #[test]
    fn canonicalize_resolves_both_paths_and_requires_them_to_exist() {
        let dir = TempDir::new("local-canon");
        dir.write("a/b.txt", b"x");
        let (root, target) = LocalFileSystem.canonicalize(&path(&dir, ""), &path(&dir, "a/../a/b.txt")).unwrap();
        assert!(target.starts_with(&root) && target.ends_with("b.txt"), "{root} {target}");
        assert!(LocalFileSystem.canonicalize(&path(&dir, ""), &path(&dir, "missing")).is_err());
        assert!(LocalFileSystem.is_dir(&path(&dir, "a")).unwrap());
        assert!(!LocalFileSystem.is_dir(&path(&dir, "a/b.txt")).unwrap());
    }
}
