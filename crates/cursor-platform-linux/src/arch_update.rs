//! Arch Linux package verification, `pkexec pacman -U` installation, and post-update
//! KWin/tray lifecycle helpers.

use std::path::Path;

use cursor_core::i18n::t_cur;
#[cfg(target_os = "linux")]
use cursor_core::i18n::t_cur_fmt;

pub const ARCH_PACKAGE_NAME: &str = "filide-fluctus-cursor";
pub const KWIN_PLUGIN_INSTALLED_PATH: &str =
    "/usr/lib/qt6/plugins/kwin/effects/plugins/fluctuscursor.so";
pub const KWIN_ABI_ARCHIVE_PATH: &str = "usr/share/filide-fluctus-cursor/kwin-abi-version";
#[cfg(target_os = "linux")]
const TRAY_INSTALLED_PATH: &str = "/usr/bin/fluctus-cursor-tray";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchPkgInfo {
    pub pkgname: String,
    pub pkgver: String,
    pub arch: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchPackageCheck {
    Compatible,
    KwinAbiMismatch { pkg_kwin: String, host_kwin: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkexecOutcome {
    Installed,
    Cancelled,
    AuthUnavailable,
    Failed(String),
}

/// Returns true if `/etc/os-release` identifies Arch Linux or an Arch-based distro (`ID_LIKE=arch`).
pub fn is_arch_os_release(raw: &str) -> bool {
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("ID=") {
            let unquoted = value.trim_matches(['"', '\'']).trim();
            if unquoted.eq_ignore_ascii_case("arch") {
                return true;
            }
        } else if let Some(value) = trimmed.strip_prefix("ID_LIKE=") {
            let unquoted = value.trim_matches(['"', '\'']);
            if unquoted
                .split_whitespace()
                .any(|token| token.eq_ignore_ascii_case("arch"))
            {
                return true;
            }
        }
    }
    false
}

pub fn is_arch_x86_64() -> bool {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .is_some_and(|raw| is_arch_os_release(&raw))
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        false
    }
}

pub fn is_in_app_update_supported() -> bool {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        use crate::http::{command_exists, is_available};
        is_arch_x86_64()
            && is_available()
            && command_exists("pacman")
            && command_exists("pkexec")
            && command_exists("tar")
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        false
    }
}

/// Extracts the upstream version component from an Arch `pkgver` (strips optional `epoch:` and `-pkgrel`).
pub fn upstream_version(pkgver: &str) -> &str {
    let trimmed = pkgver.trim();
    let without_epoch = trimmed.split_once(':').map_or(trimmed, |(_, rest)| rest);
    without_epoch
        .rsplit_once('-')
        .map_or(without_epoch, |(ver, _)| ver)
}

pub fn parse_pkginfo(raw: &str) -> Result<ArchPkgInfo, String> {
    let mut pkgname: Option<String> = None;
    let mut pkgver: Option<String> = None;
    let mut arch: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "pkgname" if !value.is_empty() => pkgname = Some(value.to_owned()),
            "pkgver" if !value.is_empty() => pkgver = Some(value.to_owned()),
            "arch" if !value.is_empty() => arch = Some(value.to_owned()),
            _ => {}
        }
    }

    Ok(ArchPkgInfo {
        pkgname: pkgname
            .ok_or_else(|| t_cur("errors.platform.arch_pkginfo_missing_pkgname").to_owned())?,
        pkgver: pkgver
            .ok_or_else(|| t_cur("errors.platform.arch_pkginfo_missing_pkgver").to_owned())?,
        arch: arch.ok_or_else(|| t_cur("errors.platform.arch_pkginfo_missing_arch").to_owned())?,
    })
}

pub fn parse_pacman_query_version(stdout: &str, expected_pkg: &str) -> Option<String> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut parts = line.split_whitespace();
    let pkg = parts.next()?;
    let ver = parts.next()?;
    if pkg == expected_pkg && !ver.is_empty() {
        Some(upstream_version(ver).to_owned())
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn extract_archive_member(pkg_path: &Path, member: &str) -> std::io::Result<std::process::Output> {
    std::process::Command::new("tar")
        .args(["--zstd", "-xOf"])
        .arg(pkg_path)
        .arg(member)
        .output()
}

#[cfg(target_os = "linux")]
pub fn host_kwin_version() -> Option<String> {
    let output = std::process::Command::new("pacman")
        .env("LC_ALL", "C")
        .args(["-Q", "kwin"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_pacman_query_version(&stdout, "kwin")
}

#[cfg(not(target_os = "linux"))]
pub fn host_kwin_version() -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
pub fn inspect_arch_package(
    pkg_path: &Path,
    expected_tag: &str,
) -> Result<ArchPackageCheck, String> {
    let pkginfo_out = extract_archive_member(pkg_path, ".PKGINFO").map_err(|err| {
        let err_s = err.to_string();
        t_cur_fmt("errors.platform.arch_read_meta_failed", &[("err", &err_s)])
    })?;
    if !pkginfo_out.status.success() {
        let stderr = String::from_utf8_lossy(&pkginfo_out.stderr);
        return Err(t_cur_fmt(
            "errors.platform.arch_missing_pkginfo",
            &[("err", stderr.trim())],
        ));
    }
    let pkginfo_text = std::str::from_utf8(&pkginfo_out.stdout)
        .map_err(|_| t_cur("errors.platform.arch_pkginfo_not_utf8").to_owned())?;
    let info = parse_pkginfo(pkginfo_text)?;

    if info.pkgname != ARCH_PACKAGE_NAME {
        return Err(t_cur_fmt(
            "errors.platform.arch_name_mismatch",
            &[("expected", ARCH_PACKAGE_NAME), ("actual", &info.pkgname)],
        ));
    }
    if info.arch != "x86_64" {
        return Err(t_cur_fmt(
            "errors.platform.arch_arch_mismatch",
            &[("actual", &info.arch)],
        ));
    }
    let expected_ver = expected_tag.trim().trim_start_matches(['v', 'V']);
    let actual_ver = upstream_version(&info.pkgver);
    if actual_ver != expected_ver {
        return Err(t_cur_fmt(
            "errors.platform.arch_ver_mismatch",
            &[("expected", expected_ver), ("actual", actual_ver)],
        ));
    }

    // Older releases (e.g. v2.1.1) predate `kwin-abi-version`; treat absence as compatible.
    if let Ok(abi_out) = extract_archive_member(pkg_path, KWIN_ABI_ARCHIVE_PATH) {
        if abi_out.status.success() {
            if let Ok(raw_abi) = std::str::from_utf8(&abi_out.stdout) {
                let pkg_kwin = upstream_version(raw_abi).trim();
                if !pkg_kwin.is_empty() {
                    if let Some(host_kwin) = host_kwin_version() {
                        if upstream_version(&host_kwin) != pkg_kwin {
                            return Ok(ArchPackageCheck::KwinAbiMismatch {
                                pkg_kwin: pkg_kwin.to_owned(),
                                host_kwin,
                            });
                        }
                    }
                }
            }
        }
    }

    Ok(ArchPackageCheck::Compatible)
}

#[cfg(not(target_os = "linux"))]
pub fn inspect_arch_package(
    _pkg_path: &Path,
    _expected_tag: &str,
) -> Result<ArchPackageCheck, String> {
    Err(t_cur("errors.platform.arch_linux_only").to_owned())
}

#[cfg(target_os = "linux")]
pub fn is_owned_by_arch_package(exe_path: &Path) -> bool {
    let Ok(canonical) = std::fs::canonicalize(exe_path) else {
        return false;
    };
    let Ok(output) = std::process::Command::new("pacman")
        .env("LC_ALL", "C")
        .args(["-Qoq"])
        .arg(&canonical)
        .output()
    else {
        return false;
    };
    output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == ARCH_PACKAGE_NAME
}

#[cfg(not(target_os = "linux"))]
pub fn is_owned_by_arch_package(_exe_path: &Path) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn condense_command_error(stdout: &[u8], stderr: &[u8]) -> String {
    let err = String::from_utf8_lossy(stderr);
    let out = String::from_utf8_lossy(stdout);
    let text = if !err.trim().is_empty() {
        err.trim()
    } else {
        out.trim()
    };
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return t_cur("errors.platform.unknown_error").to_owned();
    }
    let start = lines.len().saturating_sub(4);
    lines[start..].join(" | ")
}

#[cfg(target_os = "linux")]
pub fn install_package_via_pkexec(pkg_path: &Path) -> PkexecOutcome {
    let canonical = match std::fs::canonicalize(pkg_path) {
        Ok(p) => p,
        Err(err) => {
            let err_s = err.to_string();
            return PkexecOutcome::Failed(t_cur_fmt(
                "errors.platform.arch_resolve_path_failed",
                &[("err", &err_s)],
            ));
        }
    };
    let is_pkg_archive = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".pkg.tar.zst"));
    if !canonical.is_absolute() || !is_pkg_archive {
        return PkexecOutcome::Failed(t_cur("errors.platform.arch_invalid_pkg_path").to_owned());
    }

    let output = match std::process::Command::new("pkexec")
        .env("LC_ALL", "C")
        .args(["/usr/bin/pacman", "-U", "--noconfirm", "--"])
        .arg(&canonical)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            let err_s = err.to_string();
            return PkexecOutcome::Failed(t_cur_fmt(
                "errors.platform.arch_exec_pkexec_failed",
                &[("err", &err_s)],
            ));
        }
    };

    match output.status.code() {
        Some(0) => PkexecOutcome::Installed,
        Some(126) => PkexecOutcome::Cancelled,
        Some(127) => PkexecOutcome::AuthUnavailable,
        _ => PkexecOutcome::Failed(condense_command_error(&output.stdout, &output.stderr)),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn install_package_via_pkexec(_pkg_path: &Path) -> PkexecOutcome {
    PkexecOutcome::Failed(t_cur("errors.platform.arch_only").to_owned())
}

#[cfg(target_os = "linux")]
fn qdbus_command() -> Option<&'static str> {
    if crate::http::command_exists("qdbus6") {
        Some("qdbus6")
    } else if crate::http::command_exists("qdbus") {
        Some("qdbus")
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
pub fn is_kwin_effect_loaded() -> bool {
    let Some(cmd) = qdbus_command() else {
        return false;
    };
    let Ok(output) = std::process::Command::new(cmd)
        .args([
            "org.kde.KWin",
            "/Effects",
            "isEffectLoaded",
            "fluctuscursor",
        ])
        .output()
    else {
        return false;
    };
    output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "true"
}

#[cfg(not(target_os = "linux"))]
pub fn is_kwin_effect_loaded() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub fn reload_kwin_effect() -> Result<(), String> {
    let cmd =
        qdbus_command().ok_or_else(|| t_cur("errors.platform.arch_qdbus_missing").to_owned())?;
    let unload = std::process::Command::new(cmd)
        .args(["org.kde.KWin", "/Effects", "unloadEffect", "fluctuscursor"])
        .output()
        .map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt(
                "errors.platform.arch_kwin_unload_failed",
                &[("err", &err_s)],
            )
        })?;
    if !unload.status.success() {
        let detail = condense_command_error(&unload.stdout, &unload.stderr);
        return Err(t_cur_fmt(
            "errors.platform.arch_kwin_unload_failed",
            &[("err", &detail)],
        ));
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    let load = std::process::Command::new(cmd)
        .args(["org.kde.KWin", "/Effects", "loadEffect", "fluctuscursor"])
        .output()
        .map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt(
                "errors.platform.arch_kwin_reload_failed",
                &[("err", &err_s)],
            )
        })?;
    if !load.status.success() {
        let detail = condense_command_error(&load.stdout, &load.stderr);
        return Err(t_cur_fmt(
            "errors.platform.arch_kwin_reload_failed",
            &[("err", &detail)],
        ));
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn reload_kwin_effect() -> Result<(), String> {
    Err(t_cur("errors.platform.kde_linux_only").to_owned())
}

#[cfg(target_os = "linux")]
fn is_owned_tray_process(pid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;

    if pid == 0 {
        return false;
    }
    let Ok(raw_pid) = i32::try_from(pid) else {
        return false;
    };
    let proc_dir = Path::new("/proc").join(pid.to_string());
    let Ok(meta) = std::fs::metadata(&proc_dir) else {
        return false;
    };
    // SAFETY: `geteuid` takes no arguments and cannot fail.
    let euid = unsafe { libc::geteuid() };
    if meta.uid() != euid {
        return false;
    }
    // SAFETY: Signal 0 probes process existence without sending a signal.
    if unsafe { libc::kill(raw_pid, 0) } != 0 {
        return false;
    }
    let Ok(cmdline) = std::fs::read(proc_dir.join("cmdline")) else {
        return false;
    };
    let Some(argv0) = cmdline.split(|&b| b == 0).next() else {
        return false;
    };
    let argv0_str = String::from_utf8_lossy(argv0);
    Path::new(argv0_str.as_ref())
        .file_name()
        .and_then(|n| n.to_str())
        == Some("fluctus-cursor-tray")
}

#[cfg(target_os = "linux")]
pub fn find_running_tray_pid() -> Option<u32> {
    if let Ok(content) = std::fs::read_to_string(crate::single_instance::tray_lock_path()) {
        if let Some(pid) = content
            .lines()
            .next()
            .and_then(|l| l.trim().parse::<u32>().ok())
        {
            if is_owned_tray_process(pid) {
                return Some(pid);
            }
        }
    }
    // Fallback for older tray builds that do not write a lock file yet.
    let entries = std::fs::read_dir("/proc").ok()?;
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if is_owned_tray_process(pid) {
            return Some(pid);
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
pub fn find_running_tray_pid() -> Option<u32> {
    None
}

#[cfg(target_os = "linux")]
pub fn spawn_detached_in_scope(program: &Path, args: &[String]) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut cmd = if crate::http::command_exists("systemd-run") {
        let mut c = Command::new("systemd-run");
        c.args(["--user", "--scope", "--collect", "--"])
            .arg(program)
            .args(args);
        c
    } else {
        let mut c = Command::new(program);
        c.args(args).process_group(0);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().map(|_| ())
}

#[cfg(not(target_os = "linux"))]
pub fn spawn_detached_in_scope(_program: &Path, _args: &[String]) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "systemd scope spawn is Linux-only",
    ))
}

#[cfg(target_os = "linux")]
pub fn restart_tray(tray_pid: u32) -> Result<(), String> {
    if is_owned_tray_process(tray_pid) {
        let raw_pid = i32::try_from(tray_pid).map_err(|_| {
            let pid_s = tray_pid.to_string();
            t_cur_fmt("errors.platform.arch_invalid_tray_pid", &[("pid", &pid_s)])
        })?;
        let mut exited = false;
        // SAFETY: Verified above that `tray_pid` belongs to the current user and matches `fluctus-cursor-tray`.
        let rc = unsafe { libc::kill(raw_pid, libc::SIGTERM) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ESRCH) {
                exited = true;
            } else {
                let err_s = err.to_string();
                return Err(t_cur_fmt(
                    "errors.platform.arch_stop_tray_failed",
                    &[("err", &err_s)],
                ));
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !exited && std::time::Instant::now() < deadline {
            // SAFETY: Signal 0 only probes process existence.
            let probe = unsafe { libc::kill(raw_pid, 0) };
            if probe != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
                exited = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if !exited {
            let pid_s = tray_pid.to_string();
            return Err(t_cur_fmt(
                "errors.platform.arch_tray_exit_timeout",
                &[("pid", &pid_s)],
            ));
        }
    }

    let tray_bin = Path::new(TRAY_INSTALLED_PATH);
    if tray_bin.is_file() {
        spawn_detached_in_scope(tray_bin, &[]).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt(
                "errors.platform.arch_restart_tray_failed",
                &[("err", &err_s)],
            )
        })?;
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn restart_tray(_tray_pid: u32) -> Result<(), String> {
    Err(t_cur("errors.platform.kde_linux_only").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_arch_and_arch_like_os_release() {
        assert!(is_arch_os_release("NAME=\"Arch Linux\"\nID=arch\n"));
        assert!(is_arch_os_release("ID=endeavouros\nID_LIKE=arch\n"));
        assert!(is_arch_os_release("ID=cachyos\nID_LIKE=\"arch linux\"\n"));
        assert!(!is_arch_os_release("ID=ubuntu\nID_LIKE=debian\n"));
        assert!(!is_arch_os_release("ID=fedora\n"));
        assert!(!is_arch_os_release(""));
    }

    #[test]
    fn parses_upstream_version_pkginfo_and_pacman_query() {
        assert_eq!(upstream_version("6.8.4-3"), "6.8.4");
        assert_eq!(upstream_version("1:2.1.1-1"), "2.1.1");
        assert_eq!(upstream_version("2.1.1"), "2.1.1");

        let sample = "# Generated by makepkg\npkgname = filide-fluctus-cursor\npkgver = 2.1.2-1\narch = x86_64\ndepend = kwin\n";
        assert_eq!(
            parse_pkginfo(sample),
            Ok(ArchPkgInfo {
                pkgname: "filide-fluctus-cursor".to_owned(),
                pkgver: "2.1.2-1".to_owned(),
                arch: "x86_64".to_owned(),
            })
        );
        assert!(parse_pkginfo("pkgname = filide-fluctus-cursor\narch = x86_64\n").is_err());
        assert!(parse_pkginfo("not a kv line\n").is_err());

        assert_eq!(
            parse_pacman_query_version("kwin 6.8.4-3\n", "kwin"),
            Some("6.8.4".to_owned())
        );
        assert_eq!(parse_pacman_query_version("other 1.0.0-1\n", "kwin"), None);
        assert_eq!(parse_pacman_query_version("", "kwin"), None);
    }
}
