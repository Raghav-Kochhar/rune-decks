//! A deterministic store-only ZIP writer built on the `zip` crate. Fixed timestamps
//! (1980-01-01 00:00), no compression, entries in caller order. No comments, extra fields,
//! or platform metadata.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

pub fn write_zip(out: &Path, entries: &[(String, Vec<u8>)]) -> Result<PathBuf, String> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default())
        .system(System::Dos)
        .unix_permissions(0o644);

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        writer
            .start_file(name.as_str(), options)
            .map_err(|e| format!("{name}: {e}"))?;
        writer.write_all(data).map_err(|e| format!("{name}: {e}"))?;
    }
    let bytes = writer
        .finish()
        .map_err(|e| format!("{}: {e}", out.display()))?
        .into_inner();

    std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn writes_a_store_only_archive_with_stable_entries() {
        let dir = std::env::temp_dir().join(format!("rune-deck-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bundle.zip");
        let entries = vec![
            ("a.txt".to_string(), b"hello".to_vec()),
            ("b.bin".to_string(), vec![0u8, 1, 2, 3, 255]),
        ];
        assert_eq!(write_zip(&path, &entries).unwrap(), path);
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"PK\x03\x04"));

        let mut archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        assert_eq!(archive.len(), 2);
        for (index, (name, data)) in entries.iter().enumerate() {
            let mut file = archive.by_index(index).unwrap();
            assert_eq!(file.name().unwrap(), name.as_str());
            assert_eq!(file.compression(), CompressionMethod::Stored);
            assert_eq!(file.last_modified(), Some(DateTime::default()));
            let mut contents = Vec::new();
            file.read_to_end(&mut contents).unwrap();
            assert_eq!(&contents, data);
        }

        let first = write_zip(&dir.join("again.zip"), &entries).unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), bytes, "deterministic");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writes_an_empty_archive() {
        let dir = std::env::temp_dir().join(format!("rune-deck-zip-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("empty.zip");
        write_zip(&path, &[]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        assert_eq!(archive.len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_duplicate_names() {
        let dir = std::env::temp_dir().join(format!("rune-deck-zip-dup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entries = vec![
            ("a.txt".to_string(), b"one".to_vec()),
            ("a.txt".to_string(), b"two".to_vec()),
        ];
        let err = write_zip(&dir.join("dup.zip"), &entries).unwrap_err();
        assert!(err.contains("Duplicate filename"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
