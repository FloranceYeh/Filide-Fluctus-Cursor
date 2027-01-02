use std::io::Write;
use std::path::Path;

use flate2::write::DeflateEncoder;
use flate2::Compression;

use super::*;
use crate::test_services::TestServices;

#[test]
fn restart_only_signals_the_gui_owner() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("ffc-update-signal-{}", std::process::id()));
    let config = root.join("config.json");
    let services = Arc::new(TestServices::new(root.clone()));
    let standalone = UpdaterState::new(services.clone(), config.clone(), None);
    standalone.request_daemon_exit()?;
    assert!(!root.exists());

    let pid = std::process::id() + 1;
    let owned = UpdaterState::new(services, config.clone(), Some(pid));
    owned.request_daemon_exit()?;
    assert!(crate::update_quit_signal_path(&config, pid).exists());
    assert!(!crate::update_quit_signal_path(&config, pid + 1).exists());
    fs::remove_dir_all(root)
}

#[test]
fn completed_install_survives_worker_disconnect() -> Result<(), String> {
    let services = Arc::new(TestServices::new(std::env::temp_dir()));
    let mut updater = UpdaterState::new(services, PathBuf::from("config.json"), None);
    let (tx, rx) = mpsc::channel();
    updater.worker_rx = Some(rx);
    tx.send(WorkerResult::InstallDone {
        tag: "v2.0.0".to_owned(),
        html_url: String::new(),
        outcome: Ok(InstallOutcome::Restarting),
    })
    .map_err(|err| err.to_string())?;
    drop(tx);
    let events = updater.poll(&egui::Context::default());
    assert!(events.contains(&UpdateEvent::RestartForUpdate));
    assert!(matches!(updater.status, UpdateStatus::Installing { .. }));
    Ok(())
}

struct ZipFixtureEntry<'a> {
    name: &'a str,
    raw: &'a [u8],
    method: u16,
    data_desc: bool,
    external_attrs: u32,
    override_crc: Option<u32>,
}

impl<'a> ZipFixtureEntry<'a> {
    fn new(name: &'a str, raw: &'a [u8], method: u16) -> Self {
        Self {
            name,
            raw,
            method,
            data_desc: false,
            external_attrs: 0,
            override_crc: None,
        }
    }
}

fn build_zip_fixture(entries: &[ZipFixtureEntry<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();

    for entry in entries {
        let name = entry.name;
        let raw = entry.raw;
        let method = entry.method;
        let data_desc = entry.data_desc;
        let external_attrs = entry.external_attrs;
        let override_crc = entry.override_crc;
        let local_offset = out.len() as u32;
        let crc = override_crc.unwrap_or_else(|| crc32fast::hash(raw));
        let payload = if method == 8 {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            let _ = enc.write_all(raw);
            enc.finish().unwrap_or_default()
        } else {
            raw.to_vec()
        };
        let gp_flag: u16 = if data_desc { 1 << 3 } else { 0 };
        let name_bytes = name.as_bytes();

        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&gp_flag.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        if data_desc {
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
        } else {
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        }
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&payload);
        if data_desc {
            out.extend_from_slice(&0x0807_4b50u32.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        }

        cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&gp_flag.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&external_attrs.to_le_bytes());
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);

    let count = entries.len() as u16;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn fake_pe_bytes(len: usize) -> Vec<u8> {
    let mut data = vec![0x41u8; len.max(64)];
    data[0] = b'M';
    data[1] = b'Z';
    data
}

#[test]
fn semver_parsing_and_comparison_reject_prereleases() {
    assert_eq!(parse_stable_semver("v1.7.0"), Some((1, 7, 0)));
    assert_eq!(parse_stable_semver("2.0.3"), Some((2, 0, 3)));
    assert_eq!(parse_stable_semver("v1.7.0-rc.1"), None);
    assert_eq!(parse_stable_semver("v1.7"), None);
    assert_eq!(parse_stable_semver("v1.7.0.1"), None);

    assert!(is_newer_release("v1.7.0", "1.6.1"));
    assert!(is_newer_release("v2.0.0", "1.9.9"));
    assert!(!is_newer_release("v1.6.1", "1.6.1"));
    assert!(!is_newer_release("v1.6.0", "1.6.1"));
    assert!(!is_newer_release("v1.7.0-beta.1", "1.6.1"));
}

#[test]
fn download_url_allowlist_and_sha256_parsers_validate_strictly() {
    let valid = "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip";
    assert!(validate_release_download_url(valid).is_ok());
    for bad in [
        "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/download/v1.7.0/a.zip",
        "http://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/a.zip",
        "https://evil.example/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/a.zip",
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/../a.zip",
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/%2e%2e/a.zip",
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/a.zip?x=1",
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/a.zip#frag",
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/a.zip\0",
    ] {
        assert!(validate_release_download_url(bad).is_err(), "bad={bad}");
    }

    let hash = "a".repeat(64);
    assert_eq!(
        parse_sha256_digest(&format!("sha256:{hash}")),
        Some(hash.clone())
    );
    assert_eq!(parse_sha256_digest("not-a-hash"), None);

    let sidecar = format!("{hash}  Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip\n");
    assert_eq!(
        parse_sha256_sidecar(&sidecar, "Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip"),
        Ok(hash)
    );
    assert!(parse_sha256_sidecar(&sidecar, "other.zip").is_err());
    assert!(parse_sha256_sidecar("badhash  other.zip", "other.zip").is_err());
}

#[test]
fn parses_github_release_json_for_both_platforms_and_rejects_bad_payloads() {
    let sha_win = "1".repeat(64);
    let sha_mac = "2".repeat(64);
    let json = serde_json::json!({
        "tag_name": "v1.7.0",
        "name": "v1.7.0",
        "published_at": "2026-12-28T05:00:00Z",
        "body": "- feat: in-app updater\n- fix: ole drag",
        "html_url": "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v1.7.0",
        "draft": false,
        "prerelease": false,
        "assets": [
            {
                "name": "Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip",
                "browser_download_url": "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip",
                "size": 1234,
                "digest": format!("sha256:{sha_win}")
            },
            {
                "name": "Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip.sha256",
                "browser_download_url": "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip.sha256",
                "size": 110
            },
            {
                "name": "Filide-Fluctus-Cursor-v1.7.0-macos-universal.zip",
                "browser_download_url": "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/Filide-Fluctus-Cursor-v1.7.0-macos-universal.zip",
                "size": 5678,
                "digest": format!("sha256:{sha_mac}")
            }
        ]
    });
    let bytes = serde_json::to_vec(&json).unwrap_or_default();

    let win = parse_github_release_json(&bytes, UpdatePlatform::WindowsX64);
    assert!(win.is_ok());
    let Ok(win) = win else { return };
    assert_eq!(win.tag, "v1.7.0");
    assert_eq!(win.published_at.as_deref(), Some("2026-12-28"));
    assert_eq!(
        win.asset.as_ref().and_then(|a| a.sha256.as_deref()),
        Some(sha_win.as_str())
    );
    assert!(win
        .asset
        .as_ref()
        .and_then(|a| a.sha256_url.as_deref())
        .is_some());

    let mac = parse_github_release_json(&bytes, UpdatePlatform::MacOsUniversal);
    assert!(mac.is_ok());
    let Ok(mac) = mac else { return };
    assert_eq!(
        mac.asset.as_ref().and_then(|a| a.sha256.as_deref()),
        Some(sha_mac.as_str())
    );

    let pre = br#"{"tag_name":"v2.0.0-rc.1","prerelease":true,"draft":false,"assets":[]}"#;
    assert!(parse_github_release_json(pre, UpdatePlatform::WindowsX64).is_err());

    let tampered = br#"{"tag_name":"v1.7.0","prerelease":false,"draft":false,"assets":[{"name":"Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip","browser_download_url":"https://evil.example/a.zip","size":10}]}"#;
    assert!(parse_github_release_json(tampered, UpdatePlatform::WindowsX64).is_err());
}

#[test]
fn parses_atom_feed_skips_prereleases_and_falls_back_from_api() {
    let atom = br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <id>tag:github.com,2008:Repository/1/v2.0.0-rc.1</id>
    <updated>2026-12-28T09:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v2.0.0-rc.1"/>
    <title>v2.0.0-rc.1</title>
    <content type="html">&lt;p&gt;Pre&lt;/p&gt;</content>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/v1.8.0</id>
    <updated>2026-12-27T08:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v1.8.0"/>
    <title>Release 1.8.0</title>
    <content type="html">&lt;ul&gt;&lt;li&gt;Auto update &amp;amp; check&lt;/li&gt;&lt;/ul&gt;</content>
  </entry>
</feed>"#;

    let parsed = parse_releases_atom(atom, UpdatePlatform::WindowsX64);
    assert!(parsed.is_ok());
    let Ok(info) = parsed else { return };
    assert_eq!(info.tag, "v1.8.0");
    assert_eq!(info.published_at.as_deref(), Some("2026-12-27"));
    assert!(info.notes.contains("Auto update & check"));
    assert!(info.asset.as_ref().is_some_and(|a| a.sha256_url.is_some()));

    let mut services = TestServices::new(std::env::temp_dir().join("ffc-updater-fallback-test"));
    // Primary API URL intentionally missing from mock map to simulate 403 rate limit.
    services
        .responses
        .insert(RELEASES_ATOM_URL.to_owned(), atom.to_vec());
    let fetched = fetch_latest_release(&services, UpdatePlatform::WindowsX64);
    assert_eq!(fetched.ok().map(|r| r.tag), Some("v1.8.0".to_owned()));
}

#[test]
fn download_verification_fails_closed_on_sha256_mismatch() {
    let zip = build_zip_fixture(&[ZipFixtureEntry::new(
        "Filide-Fluctus-Cursor.exe",
        &fake_pe_bytes(128),
        8,
    )]);
    let url = "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.8.0/Filide-Fluctus-Cursor-v1.8.0-windows-x64.zip";
    let sha_url = format!("{url}.sha256");

    let mut services = TestServices::new(std::env::temp_dir().join("ffc-updater-sha-test"));
    services.responses.insert(url.to_owned(), zip.clone());
    services.responses.insert(
        sha_url.clone(),
        format!(
            "{}  Filide-Fluctus-Cursor-v1.8.0-windows-x64.zip",
            "0".repeat(64)
        )
        .into_bytes(),
    );
    let release = ReleaseInfo {
        tag: "v1.8.0".to_owned(),
        name: "v1.8.0".to_owned(),
        published_at: None,
        notes: String::new(),
        html_url: "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v1.8.0"
            .to_owned(),
        asset: Some(ReleaseAsset {
            name: "Filide-Fluctus-Cursor-v1.8.0-windows-x64.zip".to_owned(),
            download_url: url.to_owned(),
            size_bytes: zip.len() as u64,
            sha256: None,
            sha256_url: Some(sha_url.clone()),
        }),
    };
    assert!(download_and_verify_release(&services, &release).is_err());

    let valid_sha = sha256_hex(&zip);
    services.responses.insert(
        sha_url,
        format!("{valid_sha}  Filide-Fluctus-Cursor-v1.8.0-windows-x64.zip").into_bytes(),
    );
    let ok = download_and_verify_release(&services, &release);
    assert!(ok.is_ok());
}

#[test]
fn zip_extractor_handles_deflate_stored_data_descriptor_and_rejects_attacks() {
    let pe = fake_pe_bytes(256);

    let deflate_dd = build_zip_fixture(&[
        ZipFixtureEntry {
            data_desc: true,
            ..ZipFixtureEntry::new("Filide-Fluctus-Cursor.exe", &pe, 8)
        },
        ZipFixtureEntry::new("README.md", b"hello", 0),
    ]);
    assert_eq!(
        crate::zip_extract::extract_windows_release_exe(&deflate_dd, 1024),
        Ok(pe.clone())
    );

    let stored_nested = build_zip_fixture(&[ZipFixtureEntry::new(
        "Filide-Fluctus-Cursor-v1.8.0-windows-x64/Filide-Fluctus-Cursor.exe",
        &pe,
        0,
    )]);
    assert_eq!(
        crate::zip_extract::extract_windows_release_exe(&stored_nested, 1024),
        Ok(pe.clone())
    );

    let bad_crc = build_zip_fixture(&[ZipFixtureEntry {
        override_crc: Some(0xdead),
        ..ZipFixtureEntry::new("Filide-Fluctus-Cursor.exe", &pe, 8)
    }]);
    assert!(crate::zip_extract::extract_windows_release_exe(&bad_crc, 1024).is_err());

    let traversal =
        build_zip_fixture(&[ZipFixtureEntry::new("../Filide-Fluctus-Cursor.exe", &pe, 0)]);
    assert!(crate::zip_extract::extract_windows_release_exe(&traversal, 1024).is_err());

    let abs_path = build_zip_fixture(&[ZipFixtureEntry::new("/Filide-Fluctus-Cursor.exe", &pe, 0)]);
    assert!(crate::zip_extract::extract_windows_release_exe(&abs_path, 1024).is_err());

    let drive_path = build_zip_fixture(&[ZipFixtureEntry::new(
        "C:\\Filide-Fluctus-Cursor.exe",
        &pe,
        0,
    )]);
    assert!(crate::zip_extract::extract_windows_release_exe(&drive_path, 1024).is_err());

    let symlink_mode = 0o120_777u32 << 16;
    let symlink = build_zip_fixture(&[ZipFixtureEntry {
        external_attrs: symlink_mode,
        ..ZipFixtureEntry::new("Filide-Fluctus-Cursor.exe", &pe, 0)
    }]);
    assert!(crate::zip_extract::extract_windows_release_exe(&symlink, 1024).is_err());

    let bomb = build_zip_fixture(&[ZipFixtureEntry::new("Filide-Fluctus-Cursor.exe", &pe, 8)]);
    assert!(crate::zip_extract::extract_windows_release_exe(&bomb, 128).is_err());

    let not_pe = build_zip_fixture(&[ZipFixtureEntry::new(
        "Filide-Fluctus-Cursor.exe",
        b"not-a-pe-file",
        0,
    )]);
    assert!(crate::zip_extract::extract_windows_release_exe(&not_pe, 1024).is_err());

    let missing = build_zip_fixture(&[ZipFixtureEntry::new("README.md", b"docs", 0)]);
    assert!(crate::zip_extract::extract_windows_release_exe(&missing, 1024).is_err());

    assert_eq!(
        detect_macos_app_bundle(Path::new(
            "/Applications/Filide Fluctus Cursor.app/Contents/MacOS/Filide-Fluctus-Cursor"
        )),
        Some(PathBuf::from("/Applications/Filide Fluctus Cursor.app"))
    );
    assert_eq!(
        detect_macos_app_bundle(Path::new("/usr/local/bin/Filide-Fluctus-Cursor")),
        None
    );
}

#[test]
fn parses_and_verifies_arch_linux_release_asset_from_json_and_atom() {
    let sha_arch = "3".repeat(64);
    let pkg_name = "Filide-Fluctus-Cursor-v2.2.0-archlinux-x86_64.pkg.tar.zst";
    let pkg_url = format!(
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v2.2.0/{pkg_name}"
    );
    let sha_url = format!("{pkg_url}.sha256");

    let json = serde_json::json!({
        "tag_name": "v2.2.0",
        "name": "v2.2.0",
        "published_at": "2026-12-30T08:00:00Z",
        "body": "- feat: arch auto-update",
        "html_url": "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v2.2.0",
        "draft": false,
        "prerelease": false,
        "assets": [
            {
                "name": pkg_name,
                "browser_download_url": pkg_url,
                "size": 4096,
                "digest": format!("sha256:{sha_arch}")
            },
            {
                "name": format!("{pkg_name}.sha256"),
                "browser_download_url": sha_url,
                "size": 120
            }
        ]
    });
    let bytes = serde_json::to_vec(&json).unwrap_or_default();
    let parsed_json = parse_github_release_json(&bytes, UpdatePlatform::ArchLinuxX64);
    assert!(parsed_json.is_ok());
    let Ok(release) = parsed_json else { return };
    assert_eq!(
        release.asset.as_ref().map(|a| a.name.as_str()),
        Some(pkg_name)
    );
    assert_eq!(
        release.asset.as_ref().and_then(|a| a.sha256.as_deref()),
        Some(sha_arch.as_str())
    );
    assert_eq!(
        release.asset.as_ref().and_then(|a| a.sha256_url.as_deref()),
        Some(sha_url.as_str())
    );

    let atom = br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <id>tag:github.com,2008:Repository/1/v2.2.0</id>
    <updated>2026-12-30T08:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v2.2.0"/>
    <title>v2.2.0</title>
    <content type="html">&lt;p&gt;Arch update&lt;/p&gt;</content>
  </entry>
</feed>"#;
    let parsed_atom = parse_releases_atom(atom, UpdatePlatform::ArchLinuxX64);
    assert!(parsed_atom.is_ok());
    let Ok(atom_release) = parsed_atom else {
        return;
    };
    assert_eq!(
        atom_release.asset.as_ref().map(|a| a.name.as_str()),
        Some(pkg_name)
    );
    assert_eq!(
        atom_release
            .asset
            .as_ref()
            .and_then(|a| a.sha256_url.as_deref()),
        Some(sha_url.as_str())
    );

    let fake_pkg = b"fake-zst-package-bytes".to_vec();
    let valid_sha = sha256_hex(&fake_pkg);
    let mut services = TestServices::new(std::env::temp_dir().join("ffc-arch-updater-sha-test"));
    services.responses.insert(pkg_url.clone(), fake_pkg.clone());
    services.responses.insert(
        sha_url.clone(),
        format!("{}  {pkg_name}\n", "0".repeat(64)).into_bytes(),
    );
    let check_release = ReleaseInfo {
        tag: "v2.2.0".to_owned(),
        name: "v2.2.0".to_owned(),
        published_at: None,
        notes: String::new(),
        html_url: "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v2.2.0"
            .to_owned(),
        asset: Some(ReleaseAsset {
            name: pkg_name.to_owned(),
            download_url: pkg_url,
            size_bytes: fake_pkg.len() as u64,
            sha256: None,
            sha256_url: Some(sha_url.clone()),
        }),
    };
    assert!(download_and_verify_release(&services, &check_release).is_err());

    services
        .responses
        .insert(sha_url, format!("{valid_sha}  {pkg_name}\n").into_bytes());
    assert!(download_and_verify_release(&services, &check_release).is_ok());
}
