//! Everything that talks to Windows. All `unsafe` code lives in this module.

#![allow(unsafe_code)]

pub mod autostart;
pub mod capture;
pub mod clipboard;
pub mod compression;
pub mod crypto;
pub mod d2d;
pub mod decode;
pub mod desktop;
pub mod dialog;
pub mod dragdrop;
pub mod hotkey;
pub mod http;
pub mod installed;
pub mod png;
pub mod process;
pub mod sandbox;
pub mod scroll_input;
pub mod tray;
pub mod window;

pub use windows::core::Result;
