//! Saving an image as a PNG file.

use std::path::Path;

use crate::image::Image;
use crate::platform::{Result, dialog, png, process};

/// Default name for a new file, from the current local time.
pub fn file_name() -> String {
    format!("Snipr_{}.png", process::timestamp())
}

/// Asks where to save. Returns `false` when the user cancels.
pub fn save_as(image: &Image) -> Result<bool> {
    match dialog::ask_save_path(&file_name())? {
        Some(path) => save(&path, image).map(|()| true),
        None => Ok(false),
    }
}

/// `std::fs::write` truncates first, so overwriting a larger file leaves none of
/// its old bytes behind.
fn save(path: &Path, image: &Image) -> Result<()> {
    Ok(std::fs::write(path, png::encode(image)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overwriting_a_larger_file_leaves_nothing_behind() {
        // Also initializes COM for this thread; DPI may already be set.
        let _ = process::init();
        let image = Image {
            width: 2,
            height: 2,
            pixels: vec![9; 16],
        };
        let path = std::env::temp_dir().join("snipr-pro-test-overwrite.png");
        std::fs::write(&path, vec![0xAA; 100_000]).unwrap();
        save(&path, &image).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), png::encode(&image).unwrap());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_name_is_valid_and_sortable() {
        let name = file_name();
        assert_eq!(name.len(), "Snipr_2026-12-25_09-05-07.png".len());
        assert!(!name.contains([':', '/', '\\', ' ']));
    }
}
