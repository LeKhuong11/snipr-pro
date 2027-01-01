//! Reads text from pictures with Tesseract, which runs as a separate program.

pub mod download;
pub mod engine;
pub mod files;
pub mod pieces;
pub mod prepare;
pub mod reading;
pub mod zeros;

/// In the order they are shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Vietnamese,
    English,
    Japanese,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::Vietnamese, Self::English, Self::Japanese];

    pub fn name(self) -> &'static str {
        match self {
            Self::Vietnamese => "Tiếng Việt",
            Self::English => "English",
            Self::Japanese => "日本語",
        }
    }

    /// The name Tesseract uses.
    pub fn code(self) -> &'static str {
        match self {
            Self::Vietnamese => "vie",
            Self::English => "eng",
            Self::Japanese => "jpn",
        }
    }
}
