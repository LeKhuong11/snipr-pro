//! Choices kept between runs, in a small `key=value` file.

use std::path::PathBuf;

use crate::config::layout::text_panel::{NARROWEST, WIDEST, WIDTH};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Index of the chosen color and stroke width.
    pub color: usize,
    pub width: usize,
    /// Redact with a solid color instead of a mosaic.
    pub solid: bool,
    /// Whether PrtScn starts a capture too.
    pub print_screen: bool,
    /// Whether to tell the user about newer versions.
    pub check_updates: bool,
    /// Of the panel with the text that was read, at 100% scaling.
    pub text_width: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            color: 0,
            width: 1,
            solid: false,
            print_screen: true,
            check_updates: false,
            text_width: WIDTH,
        }
    }
}

impl Settings {
    /// Lines that are missing or damaged keep their default.
    fn parse(text: &str) -> Self {
        fn read<T: std::str::FromStr>(target: &mut T, value: &str) {
            if let Ok(value) = value.parse() {
                *target = value;
            }
        }
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "color" => read(&mut settings.color, value),
                "width" => read(&mut settings.width, value),
                "solid" => read(&mut settings.solid, value),
                "print_screen" => read(&mut settings.print_screen, value),
                "check_updates" => read(&mut settings.check_updates, value),
                "text_width" => read(&mut settings.text_width, value),
                _ => {}
            }
        }
        settings.text_width = settings.text_width.clamp(NARROWEST, WIDEST);
        settings
    }

    fn to_text(self) -> String {
        format!(
            "color={}\nwidth={}\nsolid={}\nprint_screen={}\ncheck_updates={}\ntext_width={}\n",
            self.color,
            self.width,
            self.solid,
            self.print_screen,
            self.check_updates,
            self.text_width
        )
    }
}

/// Held by tests that save, as they share one file.
#[cfg(test)]
pub static TEST_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn path() -> Option<PathBuf> {
    let folder = if cfg!(test) {
        // Tests must not change the user's own settings.
        std::env::temp_dir().join("snipr-pro-test-settings")
    } else {
        PathBuf::from(std::env::var_os("APPDATA")?).join("snipr-pro")
    };
    Some(folder.join("settings.ini"))
}

pub fn load() -> Settings {
    let text = path().and_then(|path| std::fs::read_to_string(path).ok());
    text.map_or_else(Settings::default, |text| Settings::parse(&text))
}

/// Best effort: a choice that cannot be saved still counts until the app quits.
pub fn save(settings: Settings) {
    if let Some(path) = path() {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(path, settings.to_text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGED: Settings = Settings {
        color: 4,
        width: 2,
        solid: true,
        print_screen: false,
        check_updates: true,
        text_width: 500,
    };

    #[test]
    fn settings_survive_a_restart() {
        let _file = TEST_FILE.lock().unwrap();
        save(CHANGED);
        assert_eq!(load(), CHANGED);
        std::fs::remove_file(path().unwrap()).unwrap();
        // Missing file.
        assert_eq!(load(), Settings::default());
    }

    #[test]
    fn damaged_lines_keep_their_default() {
        assert_eq!(Settings::parse("\u{0}garbage\n=\n"), Settings::default());
        let text = "color=-1\r\nwidth = 2 \r\nsolid=maybe\r\nunknown=1";
        let expected = Settings {
            width: 2,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(text), expected);
    }

    #[test]
    fn the_text_never_becomes_too_narrow_or_wide() {
        let width = |text: &str| Settings::parse(text).text_width;
        assert_eq!(width("text_width=-5"), NARROWEST);
        assert_eq!(width("text_width=2147483647"), WIDEST);
    }

    #[test]
    fn update_checks_require_an_explicit_opt_in() {
        assert!(!Settings::default().check_updates);
        assert!(!Settings::parse("color=2\n").check_updates);
        assert!(Settings::parse("check_updates=true\n").check_updates);
    }
}
