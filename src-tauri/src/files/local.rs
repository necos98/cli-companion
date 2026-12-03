//! `FileSystem` del disco locale (workspace Windows) con `std::fs`.

use super::dto::FilesEntryKind;
use super::fs::{FileSystem, RawBody, RawEntry, RawFile, RawListing};
use std::fs::{self, File};
use std::io::Read;

pub struct LocalFileSystem;

impl FileSystem for LocalFileSystem {
    fn canonicalize(&self, root: &str, target: &str) -> Result<(String, String), String> {
        let real = |path: &str| {
            fs::canonicalize(path).map(|p| p.to_string_lossy().into_owned()).map_err(|e| format!("{path}: {e}"))
        };
        Ok((real(root)?, real(target)?))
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::testing::TempDir;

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
