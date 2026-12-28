use std::process::Command;

fn git_output(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=FFC_GIT_SHA");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/packed-refs");
    println!("cargo:rerun-if-changed=../../.git/index");

    if let Ok(head) = std::fs::read_to_string("../../.git/HEAD") {
        if let Some(reference) = head.trim().strip_prefix("ref: ") {
            println!("cargo:rerun-if-changed=../../.git/{reference}");
        }
    }

    let sha = std::env::var("FFC_GIT_SHA")
        .ok()
        .filter(|sha| !sha.trim().is_empty())
        .map(|sha| sha.trim().to_owned())
        .or_else(|| git_output(&["rev-parse", "--short=8", "HEAD"]))
        .filter(|sha| !sha.is_empty())
        .unwrap_or_else(|| "unknown".to_owned());
    let dirty = git_output(&["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|status| !status.is_empty());
    let sha = if dirty && sha != "unknown" && !sha.ends_with("-dirty") {
        format!("{sha}-dirty")
    } else {
        sha
    };

    println!("cargo:rustc-env=FFC_GIT_SHA={sha}");
}
