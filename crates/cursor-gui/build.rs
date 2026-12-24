use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use subsetter::GlyphRemapper;
use ttf_parser::Face;

const EXTRA_PUNCT: &str = "×—–·•…、。，．！？：；（）【】「」『』《》“”‘’~±";

fn collect_chars(src_dir: &Path) -> BTreeSet<char> {
    let mut chars = BTreeSet::new();
    // Always include all 95 printable ASCII characters (0x20..=0x7E).
    for code in 0x20u32..=0x7E {
        if let Some(ch) = char::from_u32(code) {
            chars.insert(ch);
        }
    }
    for ch in EXTRA_PUNCT.chars() {
        chars.insert(ch);
    }
    if let Ok(entries) = fs::read_dir(src_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                if let Ok(text) = fs::read_to_string(&path) {
                    for ch in text.chars() {
                        if (ch as u32) >= 0x20 {
                            chars.insert(ch);
                        }
                    }
                }
            }
        }
    }
    chars
}

fn subset_font(src_path: &Path, dst_path: &Path, chars: &BTreeSet<char>) {
    let data = fs::read(src_path).unwrap_or_else(|e| {
        panic!("failed to read source font {}: {e}", src_path.display());
    });
    let face = Face::parse(&data, 0).unwrap_or_else(|e| {
        panic!("failed to parse font {}: {e}", src_path.display());
    });

    let mut remapper = GlyphRemapper::new();
    remapper.remap(0); // Always preserve .notdef (GID 0).
    for &ch in chars {
        if let Some(gid) = face.glyph_index(ch) {
            remapper.remap(gid.0);
        }
    }

    match subsetter::subset(&data, 0, &remapper) {
        Ok(subset_bytes) => {
            fs::write(dst_path, subset_bytes).unwrap_or_else(|e| {
                panic!("failed to write subset font {}: {e}", dst_path.display());
            });
        }
        Err(err) => {
            println!(
                "cargo:warning=subsetter failed for {} ({err:?}); embedding full font",
                src_path.display()
            );
            fs::write(dst_path, &data).unwrap_or_else(|e| {
                panic!("failed to write fallback font {}: {e}", dst_path.display());
            });
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let fonts_dir = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .join("assets")
        .join("fonts");
    let src_dir = manifest_dir.join("src");

    println!("cargo:rerun-if-changed=src");
    let chars = collect_chars(&src_dir);

    for name in ["FilideFontSC-Regular.ttf", "FilideFontSC-SemiBold.ttf"] {
        let src_path = fonts_dir.join(name);
        let dst_path = out_dir.join(name);
        println!("cargo:rerun-if-changed={}", src_path.display());
        subset_font(&src_path, &dst_path, &chars);
    }
}
