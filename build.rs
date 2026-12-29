//! Puts the icon and the details shown in the file's Properties into the exe.
//!
//! Writes a `.res` file, which LLD links as is, so no resource compiler is needed.

use std::path::Path;
use std::{env, fs, io};

const ICON: &str = "assets/icon.ico";
const PRODUCT: &str = "Snipr Pro";
const AUTHOR: &str = "LeKhuong11";
const COPYRIGHT: &str = "Copyright (c) 2026 LeKhuong11. MIT License.";

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const US_ENGLISH: u16 = 0x0409;
const UTF16: u16 = 1200;

/// In an `.ico` file, and shorter in the exe: an id replaces the file offset.
const ICO_HEADER: usize = 6;
const ICO_ENTRY: usize = 16;
const ENTRY_WITHOUT_OFFSET: usize = 12;

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    let variable = |name| env::var(name).map_err(io::Error::other);

    // Every .res file starts with an empty resource.
    let mut res = resource(0, 0, &[]);
    add_icon(&mut res, &fs::read(ICON)?);
    res.extend(resource(
        RT_VERSION,
        1,
        &version_info(&variable("CARGO_PKG_VERSION")?),
    ));

    let path = Path::new(&variable("OUT_DIR")?).join("app.res");
    fs::write(&path, res)?;
    println!("cargo:rustc-link-arg-bins={}", path.display());
    Ok(())
}

fn resource(kind: u16, id: u16, data: &[u8]) -> Vec<u8> {
    const HEADER_SIZE: u32 = 32;
    let language = if kind == 0 { 0 } else { US_ENGLISH };
    let mut out = Vec::new();
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(HEADER_SIZE.to_le_bytes());
    // 0xFFFF: a number follows instead of a name.
    push_u16(&mut out, &[0xFFFF, kind, 0xFFFF, id]);
    push_u16(&mut out, &[0, 0, 0, language, 0, 0, 0, 0]);
    out.extend(data);
    align(&mut out);
    out
}

/// One resource per size, and a group that lists them.
fn add_icon(res: &mut Vec<u8>, ico: &[u8]) {
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut group = ico[..ICO_HEADER].to_vec();
    for (entry, id) in ico[ICO_HEADER..].chunks(ICO_ENTRY).take(count).zip(1u16..) {
        let number = |at| u32::from_le_bytes([0, 1, 2, 3].map(|i| entry[at + i])) as usize;
        let (size, offset) = (number(8), number(ENTRY_WITHOUT_OFFSET));
        res.extend(resource(RT_ICON, id, &ico[offset..offset + size]));
        group.extend(&entry[..ENTRY_WITHOUT_OFFSET]);
        group.extend(id.to_le_bytes());
    }
    res.extend(resource(RT_GROUP_ICON, 1, &group));
}

/// A `VS_VERSIONINFO` structure.
fn version_info(version: &str) -> Vec<u8> {
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0u16));
    let [major, minor, patch] = [(); 3].map(|()| parts.next().unwrap_or(0));

    let mut fixed = Vec::new();
    // Signature, structure version 1.0, then the file and the product version.
    push_u16(&mut fixed, &[0x04BD, 0xFEEF, 0, 1]);
    push_u16(&mut fixed, &[minor, major, 0, patch]);
    push_u16(&mut fixed, &[minor, major, 0, patch]);
    // Flag mask and flags, Windows NT, an application, no subtype, no date.
    for value in [0x3Fu32, 0, 0x0004_0004, 1, 0, 0, 0] {
        fixed.extend(value.to_le_bytes());
    }

    let strings = [
        ("CompanyName", AUTHOR),
        ("FileDescription", PRODUCT),
        ("FileVersion", version),
        ("InternalName", "snipr-pro"),
        ("LegalCopyright", COPYRIGHT),
        ("OriginalFilename", "snipr-pro.exe"),
        ("ProductName", PRODUCT),
        ("ProductVersion", version),
    ]
    .map(|(key, value)| {
        let text = utf16(value);
        node(key, true, text.len() / 2, &text, &[])
    });
    let table = node(
        &format!("{US_ENGLISH:04x}{UTF16:04x}"),
        true,
        0,
        &[],
        &strings,
    );
    let mut translation = Vec::new();
    push_u16(&mut translation, &[US_ENGLISH, UTF16]);
    let translation = node("Translation", false, translation.len(), &translation, &[]);
    let children = [
        node("StringFileInfo", true, 0, &[], &[table]),
        node("VarFileInfo", true, 0, &[], &[translation]),
    ];
    node("VS_VERSION_INFO", false, fixed.len(), &fixed, &children)
}

/// `value_size` counts characters for text and bytes for anything else.
fn node(
    key: &str,
    is_text: bool,
    value_size: usize,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, &[0, value_size as u16, u16::from(is_text)]);
    out.extend(utf16(key));
    align(&mut out);
    out.extend(value);
    for child in children {
        align(&mut out);
        out.extend(child);
    }
    let size = out.len() as u16;
    out[..2].copy_from_slice(&size.to_le_bytes());
    out
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn push_u16(out: &mut Vec<u8>, values: &[u16]) {
    out.extend(values.iter().flat_map(|value| value.to_le_bytes()));
}

fn align(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}
