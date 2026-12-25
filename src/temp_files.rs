//! PNG files that exist only so an image can be dragged into another app.

use std::io;
use std::path::{Path, PathBuf};

fn folder() -> PathBuf {
    std::env::temp_dir().join("snipr-pro")
}

pub fn write(name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    write_in(&folder(), name, bytes)
}

/// Best effort: a file still open in another app goes away on the next start.
pub fn clear() {
    let _ = std::fs::remove_dir_all(folder());
}

fn write_in(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join(name);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_into_a_new_folder() {
        let folder = std::env::temp_dir().join("snipr-pro-test-temp-files");
        let _ = std::fs::remove_dir_all(&folder);
        let path = write_in(&folder, "a.png", b"png").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"png");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_apps_own_folder_is_cleared() {
        assert!(folder().ends_with("snipr-pro"));
        assert_eq!(folder().parent(), Some(std::env::temp_dir().as_path()));
    }
}
