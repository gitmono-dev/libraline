//! Compatibility with the former preference file. Never change or remove it.
use std::path::Path;

// Error details come from the store and the OS. Never run user content through this filter.
pub(super) fn diagnostic(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    if message.is_ascii() {
        message
    } else {
        "Check the file, permissions and available disk space.".into()
    }
}

pub(super) fn legacy_preference(file: &Path) -> anyhow::Result<bool> {
    let metadata = file.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() >= 64 {
        return Ok(false);
    }
    Ok(matches!(
        std::fs::read_to_string(file)?.trim(),
        "zh-Hans" | "en" | "system"
    ))
}

#[test]
fn only_known_legacy_preferences_allow_first_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("language.txt");
    for code in ["en", "zh-Hans", "system"] {
        std::fs::write(&path, code).unwrap();
        assert!(legacy_preference(&path).unwrap());
    }
    for bytes in [b"unknown".as_slice(), &[b'x'; 65], &[0xff]] {
        std::fs::write(&path, bytes).unwrap();
        assert!(!legacy_preference(&path).unwrap_or(false));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}
