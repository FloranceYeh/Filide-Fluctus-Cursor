use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    let src_font = repo_root
        .join("assets")
        .join("fonts")
        .join("FilideFontSC-Regular.ttf");
    let subset_script = repo_root.join("scripts").join("subset_gui_font.py");
    let out_font = out_dir.join("FilideFontSC-GuiSubset.ttf");

    println!("cargo:rerun-if-changed={}", src_font.display());
    println!("cargo:rerun-if-changed={}", subset_script.display());
    println!("cargo:rerun-if-changed=src");

    let mut subset_ok = false;
    for python in ["python3", "python"] {
        let status = Command::new(python)
            .arg(&subset_script)
            .arg(&src_font)
            .arg(&out_font)
            .status();
        if let Ok(st) = status {
            if st.success() && out_font.exists() {
                subset_ok = true;
                break;
            }
        }
    }

    if !subset_ok {
        println!(
            "cargo:warning=Python/fontTools unavailable; embedding full FilideFontSC-Regular.ttf without subsetting"
        );
        fs::copy(&src_font, &out_font).expect("failed to copy fallback FilideFontSC-Regular.ttf");
    }
}
