//! Puts the version from Cargo.toml in the program's file properties in Windows, and says that it wants
//! the controls of today in the dialogs that Windows shows for it, not those of the year 2000.
//!
//! The icon of the program goes in as well.
//!
//! This writes the small binary blocks Windows expects (`VS_VERSIONINFO` and a manifest in a `.res` file), which
//! Microsoft's linker takes as it is. The linker used for Wine needs it in another form, which a tool beside that linker makes.

use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

const ICON: &str = "design/icon/comet.ico";
const NAME: &str = "Comet";
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |name: &str| env::var(name).unwrap_or_default();
    println!("cargo:rerun-if-changed={ICON}");
    let microsoft = var("CARGO_CFG_TARGET_ENV") == "msvc";
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let number = |name| var(name).parse::<u16>().unwrap();
    let version = [
        number("CARGO_PKG_VERSION_MAJOR"),
        number("CARGO_PKG_VERSION_MINOR"),
        number("CARGO_PKG_VERSION_PATCH"),
    ];
    let file = PathBuf::from(var("OUT_DIR")).join("version.res");
    let info = version_info(version, &var("CARGO_PKG_VERSION"));
    fs::write(&file, resource(&info, &fs::read(ICON).unwrap())).unwrap();
    if microsoft {
        println!("cargo:rustc-link-arg-bins={}", file.display());
        return;
    }
    let object = file.with_extension("o");
    let made = Command::new("x86_64-w64-mingw32-windres")
        .args(["-J", "res", "-O", "coff"])
        .args([&file, &object])
        .status();
    // Without that tool the program only lacks its icon and its version there.
    if made.is_ok_and(|m| m.success()) {
        println!("cargo:rustc-link-arg-bins={}", object.display());
    }
}

fn align(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

fn wide(s: &str) -> Vec<u8> {
    let units = s.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// `value_len` counts bytes, or characters when the value is text.
fn node(key: &str, is_text: bool, value: &[u8], value_len: usize, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend((value_len as u16).to_le_bytes());
    out.extend((is_text as u16).to_le_bytes());
    out.extend(wide(key));
    align(&mut out);
    out.extend(value);
    for child in children {
        align(&mut out);
        out.extend(child);
    }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out
}

fn version_info([major, minor, patch]: [u16; 3], version: &str) -> Vec<u8> {
    let high = (major as u32) << 16 | minor as u32;
    let low = (patch as u32) << 16;
    let fixed: Vec<u8> = [
        0xFEEF_04BD, // signature
        0x0001_0000, // version of this structure
        high,        // of the file
        low,
        high, // of the product
        low,
        0x3F,     // which flags below are meant
        0,        // no flags
        0x4_0004, // Windows
        1,        // a program
        0,
        0,
        0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let text = |key: &str, value: &str| {
        let v = wide(value);
        node(key, true, &v, v.len() / 2, &[])
    };
    let strings = [
        text("FileDescription", NAME),
        text("FileVersion", version),
        text("InternalName", "comet"),
        text("OriginalFilename", "comet.exe"),
        text("ProductName", NAME),
        text("ProductVersion", version),
    ];
    // Language 0409 is English, and 04B0 means Unicode.
    let table = node("040904B0", true, &[], 0, &strings);
    let translation = [0x09, 0x04, 0xB0, 0x04];
    node(
        "VS_VERSION_INFO",
        false,
        &fixed,
        fixed.len(),
        &[
            node("StringFileInfo", true, &[], 0, &[table]),
            node(
                "VarFileInfo",
                true,
                &[],
                0,
                &[node("Translation", false, &translation, 4, &[])],
            ),
        ],
    )
}

fn resource(info: &[u8], icon: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    // Every such file starts with an empty entry.
    entry(&mut out, 0, 0, 0, 0, &[]);
    // Type 3 is one size of an icon, and type 14 the list of all sizes. In the list of the file each ends with where it is,
    // and here with its number.
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    let mut list = icon[..6].to_vec();
    for n in 0..count {
        let about = &icon[6 + 16 * n as usize..][..16];
        let four = |at| u32::from_le_bytes(about[at..at + 4].try_into().unwrap()) as usize;
        let picture = &icon[four(12)..][..four(8)];
        entry(&mut out, 3, n + 1, 0x1010, 0x0409, picture);
        list.extend(&about[..12]);
        list.extend((n + 1).to_le_bytes());
    }
    entry(&mut out, 14, 1, 0x1030, 0x0409, &list);
    // Type 16 is a version, and it always has number 1.
    entry(&mut out, 16, 1, 0x30, 0x0409, info);
    // Type 24 is a manifest, and that of a program has number 1.
    entry(&mut out, 24, 1, 0x30, 0x0409, MANIFEST.as_bytes());
    out
}

fn entry(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, language: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id, 0, 0, flags, language, 0, 0, 0, 0] {
        out.extend(u16::to_le_bytes(v));
    }
    out.extend(data);
    align(out);
}
