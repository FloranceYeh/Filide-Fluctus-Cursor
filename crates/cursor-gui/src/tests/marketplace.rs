use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn sha256_matches_nist_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn parses_community_index_with_cursor_and_motion_entries() {
    let raw = r#"{
        "schema_version": 1,
        "generated_at": "2026-12-26T15:47:15Z",
        "packs": [
            {
                "type": "motion",
                "name": "Fluctus Extra",
                "version": "1.1.0",
                "author": "",
                "directory": "motion-packs/floranceyeh-fluctus-extra",
                "file": "motion-packs/floranceyeh-fluctus-extra/fluctus-extra.ffmpack",
                "size_bytes": 7014,
                "sha256": "b8087824f606c757aead73a9c91c1f7a9e12867b353fa900ac6df86e0274c986",
                "previews": [],
                "motion_count": 8,
                "preset_count": 0
            },
            {
                "type": "cursor",
                "name": "Prism Wing",
                "version": "1.0.0",
                "author": "linnin233",
                "directory": "cursor-packs/linnin233-prism-wing",
                "file": "cursor-packs/linnin233-prism-wing/prism-wing.ffcpack",
                "size_bytes": 86580,
                "sha256": "abc",
                "previews": [
                    "cursor-packs/linnin233-prism-wing/preview-light.png",
                    "cursor-packs/linnin233-prism-wing/preview-dark.png"
                ],
                "item_count": 2,
                "license": "MIT",
                "description": "test cursor"
            }
        ]
    }"#;

    let Ok(index) = serde_json::from_str::<CommunityIndex>(raw) else {
        panic!("expected valid CommunityIndex");
    };
    assert_eq!(index.packs.len(), 2);
    assert_eq!(index.packs[0].kind, CommunityPackKind::Motion);
    assert_eq!(index.packs[0].motion_count, Some(8));
    assert_eq!(index.packs[1].kind, CommunityPackKind::Cursor);
    assert_eq!(index.packs[1].license.as_deref(), Some("MIT"));
}

#[test]
fn sanitizes_urls_and_filenames() {
    let mut entry = CommunityPackEntry {
        kind: CommunityPackKind::Cursor,
        name: "Test".to_owned(),
        version: "1.0.0".to_owned(),
        author: String::new(),
        directory: "cursor-packs/a-b".to_owned(),
        file: "cursor-packs/a-b/test.ffcpack".to_owned(),
        size_bytes: 0,
        sha256: String::new(),
        previews: Vec::new(),
        item_count: None,
        light_count: None,
        dark_count: None,
        supports_seed: None,
        supports_path_invert: None,
        motion_count: None,
        attachment_count: None,
        events: Vec::new(),
        uses_physical_inputs: None,
        uses_declarative_waves: None,
        uses_effects: None,
        uses_operators: None,
        motion_names: Vec::new(),
        preset_count: None,
        description: None,
        license: None,
        homepage: None,
        min_ffc_version: None,
        download_url: None,
    };
    assert_eq!(
        entry.resolved_download_url().ok().as_deref(),
        Some("https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/cursor-packs/a-b/test.ffcpack")
    );
    assert_eq!(entry.local_filename().ok().as_deref(), Some("test.ffcpack"));

    entry.file = "../evil.ffcpack".to_owned();
    assert!(entry.resolved_download_url().is_err());

    entry.file = "cursor-packs/a-b/wrong.ffmpack".to_owned();
    assert!(entry.local_filename().is_err());

    entry.file = "cursor-packs/a-b/ok.ffcpack".to_owned();
    entry.download_url = Some("http://insecure.example/ok.ffcpack".to_owned());
    assert!(entry.resolved_download_url().is_err());

    entry.download_url = None;
    for bad_name in [
        "cursor-packs/a-b/C:evil.ffcpack",
        "cursor-packs/a-b/CON.ffcpack",
        "cursor-packs/a-b/nul.ffmpack",
        "cursor-packs/a-b/bad|name.ffcpack",
        "cursor-packs/a-b/trailing..ffcpack",
        "cursor-packs/a-b/.hidden.ffcpack",
    ] {
        entry.file = bad_name.to_owned();
        assert!(
            entry.local_filename().is_err(),
            "expected err for {bad_name}"
        );
    }
    for bad_rel in [
        "cursor-packs/a/%2e%2e/b.ffcpack",
        "cursor-packs/a%2fb.ffcpack",
        "cursor-packs/a/b.ffcpack?x=1",
        "cursor-packs/a/b.ffcpack#frag",
        "cursor-packs//b.ffcpack",
    ] {
        assert!(
            resolve_repo_relative_url(bad_rel).is_err(),
            "expected err for {bad_rel}"
        );
    }
}

#[test]
fn selects_theme_aware_png_preview_and_skips_gif() {
    let entry = CommunityPackEntry {
        kind: CommunityPackKind::Cursor,
        name: "Preview".to_owned(),
        version: "1.0.0".to_owned(),
        author: String::new(),
        directory: "cursor-packs/test".to_owned(),
        file: "cursor-packs/test/p.ffcpack".to_owned(),
        size_bytes: 0,
        sha256: String::new(),
        previews: vec![
            "cursor-packs/test/preview.gif".to_owned(),
            "cursor-packs/test/preview-light.png".to_owned(),
            "cursor-packs/test/preview-dark.png".to_owned(),
        ],
        item_count: None,
        light_count: None,
        dark_count: None,
        supports_seed: None,
        supports_path_invert: None,
        motion_count: None,
        attachment_count: None,
        events: Vec::new(),
        uses_physical_inputs: None,
        uses_declarative_waves: None,
        uses_effects: None,
        uses_operators: None,
        motion_names: Vec::new(),
        preset_count: None,
        description: None,
        license: None,
        homepage: None,
        min_ffc_version: None,
        download_url: None,
    };
    assert!(entry
        .preview_url_for_theme(ThemeVariant::Light)
        .is_some_and(|u| u.ends_with("preview-light.png")));
    assert!(entry
        .preview_url_for_theme(ThemeVariant::Dark)
        .is_some_and(|u| u.ends_with("preview-dark.png")));

    let gif_only = CommunityPackEntry {
        previews: vec!["cursor-packs/test/preview.gif".to_owned()],
        ..entry
    };
    assert!(gif_only
        .preview_url_for_theme(ThemeVariant::Light)
        .is_none());
}

#[test]
fn install_pack_bytes_verifies_sha256_and_schema() {
    let bytes = include_bytes!("../../../../assets/packs/filide-cursor.ffcpack");
    let valid_sha = sha256_hex(bytes);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("ffc-market-test-{stamp}"));

    let entry = CommunityPackEntry {
        kind: CommunityPackKind::Cursor,
        name: "Filide Cursor".to_owned(),
        version: "1.0.0".to_owned(),
        author: "FloranceYeh".to_owned(),
        directory: "cursor-packs/test-filide".to_owned(),
        file: "cursor-packs/test-filide/filide-cursor.ffcpack".to_owned(),
        size_bytes: bytes.len() as u64,
        sha256: valid_sha,
        previews: Vec::new(),
        item_count: None,
        light_count: None,
        dark_count: None,
        supports_seed: None,
        supports_path_invert: None,
        motion_count: None,
        attachment_count: None,
        events: Vec::new(),
        uses_physical_inputs: None,
        uses_declarative_waves: None,
        uses_effects: None,
        uses_operators: None,
        motion_names: Vec::new(),
        preset_count: None,
        description: None,
        license: None,
        homepage: None,
        min_ffc_version: None,
        download_url: None,
    };

    let bad_entry = CommunityPackEntry {
        sha256: "00".repeat(32),
        ..entry.clone()
    };
    assert!(install_pack_bytes(&bad_entry, bytes, &dir).is_err());
    assert!(!dir.join("filide-cursor.ffcpack").exists());

    let missing_sha_entry = CommunityPackEntry {
        sha256: String::new(),
        ..entry.clone()
    };
    assert!(install_pack_bytes(&missing_sha_entry, bytes, &dir).is_err());
    assert!(!dir.join("filide-cursor.ffcpack").exists());

    let malformed_sha_entry = CommunityPackEntry {
        sha256: "not-a-valid-sha256".to_owned(),
        ..entry.clone()
    };
    assert!(install_pack_bytes(&malformed_sha_entry, bytes, &dir).is_err());
    assert!(!dir.join("filide-cursor.ffcpack").exists());

    let wrong_size_entry = CommunityPackEntry {
        size_bytes: bytes.len() as u64 + 1,
        ..entry.clone()
    };
    assert!(install_pack_bytes(&wrong_size_entry, bytes, &dir).is_err());
    assert!(!dir.join("filide-cursor.ffcpack").exists());

    let future_version_entry = CommunityPackEntry {
        min_ffc_version: Some("99.0.0".to_owned()),
        ..entry.clone()
    };
    assert!(install_pack_bytes(&future_version_entry, bytes, &dir).is_err());
    assert!(!dir.join("filide-cursor.ffcpack").exists());

    let corrupt_bytes = b"{not json";
    let corrupt_entry = CommunityPackEntry {
        size_bytes: corrupt_bytes.len() as u64,
        sha256: sha256_hex(corrupt_bytes),
        ..entry.clone()
    };
    assert!(install_pack_bytes(&corrupt_entry, corrupt_bytes, &dir).is_err());
    assert!(!dir.join("filide-cursor.ffcpack").exists());

    let installed = install_pack_bytes(&entry, bytes, &dir);
    assert!(installed.is_ok(), "expected install success: {installed:?}");
    assert!(dir.join("filide-cursor.ffcpack").is_file());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn version_compatibility_checks_semver_triples() {
    assert!(is_version_compatible("1.5.0", "1.5.0"));
    assert!(is_version_compatible("1.5.0", "v1.4.9"));
    assert!(is_version_compatible("2.0.0", "1.9"));
    assert!(!is_version_compatible("1.5.0", "1.5.1"));
    assert!(!is_version_compatible("1.5.0", "2.0.0"));
    assert!(!is_version_compatible("1.5.0", "invalid"));
}

#[test]
fn index_cache_round_trips_and_rejects_corrupt_data() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("ffc-market-cache-idx-{stamp}"));

    assert!(read_cached_index(&dir).is_none());

    let raw = br#"{"schema_version":1,"generated_at":"2026-12-26T00:00:00Z","packs":[]}"#;
    assert!(write_cached_index(&dir, raw).is_ok());
    let loaded = read_cached_index(&dir);
    assert!(loaded.is_some_and(|idx| idx.packs.is_empty()));

    let _ = fs::write(dir.join("index.json"), b"{bad json");
    assert!(read_cached_index(&dir).is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preview_cache_round_trips_respects_ttl_and_uses_safe_names() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("ffc-market-cache-prev-{stamp}"));
    let url = "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/cursor-packs/a/preview-light.png?v=1";

    let path = preview_cache_path(&dir, url);
    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    assert!(fname.ends_with(".png"));
    assert_eq!(fname.len(), 64 + 4);
    assert!(!fname.contains('?'));

    assert!(read_cached_preview(&dir, url, Duration::from_secs(60)).is_none());
    let bytes = b"fake-png-bytes";
    assert!(write_cached_preview(&dir, url, bytes).is_ok());
    assert_eq!(
        read_cached_preview(&dir, url, Duration::from_secs(60)).as_deref(),
        Some(bytes.as_slice())
    );

    // Expire mtime beyond TTL and verify cache miss.
    if let Ok(meta) = fs::metadata(&path) {
        if let Ok(mtime) = meta.modified() {
            let _ = fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(mtime - Duration::from_secs(120)));
        }
    }
    assert!(read_cached_preview(&dir, url, Duration::from_secs(60)).is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used, clippy::unwrap_used)]
fn min_version_warning_is_non_blocking_and_accurate() {
    assert!(min_version_warning(None, "1.5.0").is_none());
    assert!(min_version_warning(Some(""), "1.5.0").is_none());
    assert!(min_version_warning(Some("1.5.0"), "1.5.0").is_none());
    assert!(min_version_warning(Some("1.4.0"), "1.5.0").is_none());
    let warn = min_version_warning(Some("2.0.0"), "1.5.0").expect("should warn");
    assert!(warn.contains("2.0.0") && warn.contains("1.5.0"));
    assert!(min_version_warning(Some("not-a-semver"), "1.5.0").is_some());

    let cursor_pack: cursor_core::CursorPack =
        serde_json::from_str(r#"{"name":"Test","min_ffc_version":"1.5.0"}"#).unwrap();
    assert_eq!(cursor_pack.min_ffc_version.as_deref(), Some("1.5.0"));

    let motion_pack: cursor_core::MotionPack =
        serde_json::from_str(r#"{"name":"Test","min_ffc_version":"2.0.0"}"#).unwrap();
    assert_eq!(motion_pack.min_ffc_version.as_deref(), Some("2.0.0"));
}

#[test]
fn paginate_range_handles_empty_partial_and_clamp() {
    assert_eq!(paginate_range(0, 0, 10), (0, 1, 0, 0));
    assert_eq!(paginate_range(0, 3, 10), (0, 1, 0, 0));
    assert_eq!(paginate_range(10, 0, 10), (0, 1, 0, 10));
    assert_eq!(paginate_range(23, 0, 10), (0, 3, 0, 10));
    assert_eq!(paginate_range(23, 1, 10), (1, 3, 10, 20));
    assert_eq!(paginate_range(23, 2, 10), (2, 3, 20, 23));
    assert_eq!(paginate_range(23, 9, 10), (2, 3, 20, 23));
}

#[test]
#[allow(clippy::expect_used)]
fn injected_services_drive_index_preview_and_verified_install_workers() {
    use crate::test_services::TestServices;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc-injected-market-{stamp}"));
    let bytes = include_bytes!("../../../../assets/packs/fluctus-extra.ffmpack");
    let preview_url = "https://example.test/preview.png";
    let download_url = "https://example.test/shared.ffmpack";
    let index = serde_json::json!({
        "schema_version": 1,
        "packs": [{
            "type": "motion", "name": "Injected pack", "version": "1.0.0",
            "file": "motion-packs/test/shared.ffmpack", "size_bytes": bytes.len(),
            "sha256": sha256_hex(bytes), "download_url": download_url
        }]
    })
    .to_string()
    .into_bytes();
    let mut mock = TestServices::new(dir.clone());
    mock.responses
        .insert(DEFAULT_INDEX_URL.into(), index.clone());
    mock.responses.insert(download_url.into(), bytes.to_vec());
    mock.responses.insert(
        preview_url.into(),
        tiny_skia::Pixmap::new(2, 2)
            .expect("pixmap")
            .encode_png()
            .expect("PNG"),
    );
    let services = Arc::new(mock);
    let mut market = MarketplaceState::new(services.clone());
    let ctx = egui::Context::default();
    market.request_refresh(&ctx);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while market.is_loading_index() {
        market.poll(&ctx);
        assert!(
            std::time::Instant::now() < deadline,
            "index worker timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let entry = market.index().expect("injected index").packs[0].clone();
    assert_eq!(
        fs::read(dir.join("cache/index.json")).expect("cache"),
        index
    );
    market.request_preview_with_key(preview_url, preview_url, &ctx);
    market.request_install(entry.clone(), dir.join("packs"), &ctx);
    let mut installed = Vec::new();
    while market.is_installing(&entry.unique_key()) || market.preview_texture(preview_url).is_none()
    {
        installed.extend(market.poll(&ctx));
        assert!(!market.preview_failed(preview_url));
        assert!(
            std::time::Instant::now() < deadline,
            "pack or preview worker timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(installed.len(), 1);
    assert_eq!(fs::read(&installed[0].path).expect("installed pack"), bytes);
    assert!(preview_cache_path(&dir.join("cache"), preview_url).exists());
    let calls = services.requests.lock().expect("requests");
    assert!(calls.contains(&(DEFAULT_INDEX_URL.into(), MAX_INDEX_BYTES)));
    assert!(calls.contains(&(download_url.into(), MAX_PACK_BYTES)));
    assert!(calls.contains(&(preview_url.into(), MAX_PREVIEW_BYTES)));
    assert_eq!(calls.len(), 3);
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
#[allow(clippy::expect_used)]
fn entry_parses_optional_cursor_counts_and_capabilities() {
    let raw_new = r#"{
        "type": "cursor",
        "name": "Example",
        "version": "1.0.0",
        "light_count": 30,
        "dark_count": 30,
        "supports_seed": true,
        "supports_path_invert": true
    }"#;
    let entry: CommunityPackEntry = serde_json::from_str(raw_new).expect("parse new entry");
    assert_eq!(entry.light_count, Some(30));
    assert_eq!(entry.dark_count, Some(30));
    assert_eq!(entry.supports_seed, Some(true));
    assert_eq!(entry.supports_path_invert, Some(true));

    let raw_legacy = r#"{
        "type": "cursor",
        "name": "Legacy",
        "version": "1.0.0"
    }"#;
    let legacy: CommunityPackEntry = serde_json::from_str(raw_legacy).expect("parse legacy entry");
    assert_eq!(legacy.light_count, None);
    assert_eq!(legacy.dark_count, None);
    assert_eq!(legacy.supports_seed, None);
    assert_eq!(legacy.supports_path_invert, None);
}

#[allow(clippy::expect_used)]
fn solid_png(r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(2, 2).expect("pixmap");
    pixmap.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    pixmap.encode_png().expect("encode png")
}

#[derive(Debug)]
struct MutableHttpServices {
    root: PathBuf,
    responses: std::sync::Mutex<HashMap<String, Vec<u8>>>,
    requests: std::sync::Mutex<Vec<String>>,
}

impl MutableHttpServices {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            responses: std::sync::Mutex::new(HashMap::new()),
            requests: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn set_response(&self, url: &str, bytes: Vec<u8>) {
        if let Ok(mut map) = self.responses.lock() {
            map.insert(url.to_owned(), bytes);
        }
    }

    fn remove_response(&self, url: &str) {
        if let Ok(mut map) = self.responses.lock() {
            map.remove(url);
        }
    }

    fn count_requests(&self, url: &str) -> usize {
        self.requests
            .lock()
            .map(|list| list.iter().filter(|u| u.as_str() == url).count())
            .unwrap_or(0)
    }
}

impl cursor_platform::PlatformServices for MutableHttpServices {
    fn capabilities(&self) -> cursor_platform::PlatformCapabilities {
        cursor_platform::PlatformCapabilities {
            https: true,
            ..Default::default()
        }
    }

    fn paths(&self) -> cursor_platform::AppPaths {
        cursor_platform::AppPaths {
            config_dir: self.root.clone(),
            cache_dir: self.root.join("cache"),
            log_dir: self.root.join("logs"),
        }
    }

    fn diagnostics(&self) -> cursor_platform::PlatformDiagnostics {
        cursor_platform::PlatformDiagnostics {
            os_version: "test backend".into(),
            elevated: None,
            system_dpi: None,
        }
    }

    fn http_get_bytes(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, cursor_platform::ServiceError> {
        self.requests
            .lock()
            .map_err(|_| cursor_platform::ServiceError::Unsupported("lock"))?
            .push(url.to_owned());
        let bytes = self
            .responses
            .lock()
            .map_err(|_| cursor_platform::ServiceError::Unsupported("lock"))?
            .get(url)
            .cloned()
            .ok_or(cursor_platform::ServiceError::Unsupported("missing url"))?;
        if bytes.len() > max_bytes {
            return Err(cursor_platform::ServiceError::Unsupported("too large"));
        }
        Ok(bytes)
    }

    fn pick_file(
        &self,
        _: cursor_platform::FileDialogKind,
    ) -> Result<Option<PathBuf>, cursor_platform::ServiceError> {
        Ok(None)
    }

    fn open_folder(&self, _: &Path) -> Result<(), cursor_platform::ServiceError> {
        Err(cursor_platform::ServiceError::Unsupported("folder"))
    }
}

#[allow(clippy::expect_used)]
fn wait_for_index(market: &mut MarketplaceState, ctx: &egui::Context) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while market.is_loading_index() {
        market.poll(ctx);
        assert!(std::time::Instant::now() < deadline, "index timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[allow(clippy::expect_used)]
fn wait_for_preview(market: &mut MarketplaceState, cache_key: &str, ctx: &egui::Context) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while market.preview_texture(cache_key).is_none() {
        market.poll(ctx);
        assert!(!market.preview_failed(cache_key), "preview failed");
        assert!(std::time::Instant::now() < deadline, "preview timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[allow(clippy::expect_used)]
fn preview_cache_key_changes_with_pack_version_and_sha256() {
    let url = "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/cursor-packs/a/preview-light.png";
    let dir = Path::new("cache-root");

    assert_eq!(preview_cache_key(url, "", ""), url);
    let k1 = preview_cache_key(url, "1.0.0", "aaa");
    let k2 = preview_cache_key(url, "1.0.1", "aaa");
    let k3 = preview_cache_key(url, "1.0.0", "bbb");
    assert_ne!(k1, k2);
    assert_ne!(k1, k3);
    assert_ne!(preview_cache_path(dir, &k1), preview_cache_path(dir, &k2));
    assert_ne!(preview_cache_path(dir, &k1), preview_cache_path(dir, &k3));

    let entry: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "cursor",
        "name": "Naiwa",
        "version": "1.0.0",
        "sha256": "aaa",
        "previews": ["cursor-packs/a/preview-light.png"],
    }))
    .expect("entry");
    let (req_url, req_key) = entry
        .preview_request_for_theme(ThemeVariant::Light)
        .expect("preview request");
    assert_eq!(req_url, url);
    assert!(!req_url.contains('\0') && !req_url.contains('?'));
    assert_eq!(req_key, k1);

    let updated = CommunityPackEntry {
        version: "1.0.1".to_owned(),
        sha256: "bbb".to_owned(),
        ..entry
    };
    let (upd_url, upd_key) = updated
        .preview_request_for_theme(ThemeVariant::Light)
        .expect("updated request");
    assert_eq!(upd_url, url);
    assert_ne!(upd_key, req_key);
}

#[test]
#[allow(clippy::expect_used)]
fn updating_pack_version_invalidates_memory_and_disk_preview_cache() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc-market-prev-update-{stamp}"));
    let preview_rel = "cursor-packs/test/preview-light.png";
    let preview_url = format!("{RAW_BASE_URL}{preview_rel}");
    let red_png = solid_png(255, 0, 0);
    let green_png = solid_png(0, 255, 0);

    let index_json = |version: &str, sha: &str| {
        serde_json::json!({
            "schema_version": 1,
            "packs": [{
                "type": "cursor",
                "name": "Naiwa",
                "version": version,
                "sha256": sha,
                "previews": [preview_rel],
            }]
        })
        .to_string()
        .into_bytes()
    };

    let services = Arc::new(MutableHttpServices::new(dir.clone()));
    services.set_response(DEFAULT_INDEX_URL, index_json("1.0.0", "sha-v1"));
    services.set_response(&preview_url, red_png);

    let mut market = MarketplaceState::new(services.clone());
    let ctx = egui::Context::default();
    market.request_refresh(&ctx);
    wait_for_index(&mut market, &ctx);

    let entry_v1 = market.index().expect("index v1").packs[0].clone();
    let (url_v1, key_v1) = entry_v1
        .preview_request_for_theme(ThemeVariant::Light)
        .expect("req v1");
    market.request_preview_with_key(&url_v1, &key_v1, &ctx);
    wait_for_preview(&mut market, &key_v1, &ctx);
    assert_eq!(services.count_requests(&preview_url), 1);

    // Update index to v1.0.1 with the same preview URL and a new PNG body.
    services.set_response(DEFAULT_INDEX_URL, index_json("1.0.1", "sha-v2"));
    services.set_response(&preview_url, green_png.clone());
    market.request_refresh(&ctx);
    wait_for_index(&mut market, &ctx);

    // Stale v1.0.0 texture is pruned from memory immediately when the new index arrives.
    assert!(market.preview_texture(&key_v1).is_none());

    let entry_v2 = market.index().expect("index v2").packs[0].clone();
    let (url_v2, key_v2) = entry_v2
        .preview_request_for_theme(ThemeVariant::Light)
        .expect("req v2");
    assert_eq!(url_v2, url_v1);
    assert_ne!(key_v2, key_v1);

    market.request_preview_with_key(&url_v2, &key_v2, &ctx);
    wait_for_preview(&mut market, &key_v2, &ctx);
    assert_eq!(services.count_requests(&preview_url), 2);
    assert_eq!(
        fs::read(preview_cache_path(&dir.join("cache"), &key_v2)).expect("cached v2"),
        green_png
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::expect_used)]
fn force_refresh_refetches_preview_even_when_version_and_sha_unchanged() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc-market-prev-force-{stamp}"));
    let preview_rel = "cursor-packs/test/preview-light.png";
    let preview_url = format!("{RAW_BASE_URL}{preview_rel}");
    let red_png = solid_png(255, 0, 0);
    let green_png = solid_png(0, 255, 0);

    let index_bytes = serde_json::json!({
        "schema_version": 1,
        "packs": [{
            "type": "cursor",
            "name": "Naiwa",
            "version": "1.0.1",
            "sha256": "same-sha",
            "previews": [preview_rel],
        }]
    })
    .to_string()
    .into_bytes();

    let services = Arc::new(MutableHttpServices::new(dir.clone()));
    services.set_response(DEFAULT_INDEX_URL, index_bytes);
    services.set_response(&preview_url, red_png);

    let mut market = MarketplaceState::new(services.clone());
    let ctx = egui::Context::default();
    market.request_refresh(&ctx);
    wait_for_index(&mut market, &ctx);

    let entry = market.index().expect("index").packs[0].clone();
    let (url, key) = entry
        .preview_request_for_theme(ThemeVariant::Light)
        .expect("req");
    market.request_preview_with_key(&url, &key, &ctx);
    wait_for_preview(&mut market, &key, &ctx);
    assert_eq!(services.count_requests(&preview_url), 1);

    // Replace remote image while keeping version & sha256 identical, then force-refresh.
    services.set_response(&preview_url, green_png.clone());
    market.request_force_refresh(&ctx);
    wait_for_index(&mut market, &ctx);
    assert!(market.preview_texture(&key).is_none());

    market.request_preview_with_key(&url, &key, &ctx);
    wait_for_preview(&mut market, &key, &ctx);
    assert_eq!(services.count_requests(&preview_url), 2);
    assert_eq!(
        fs::read(preview_cache_path(&dir.join("cache"), &key)).expect("overwritten cache"),
        green_png
    );

    // When the network fetch fails during force-refresh, fall back to valid disk cache.
    services.remove_response(&preview_url);
    market.request_force_refresh(&ctx);
    wait_for_index(&mut market, &ctx);
    assert!(market.preview_texture(&key).is_none());
    market.request_preview_with_key(&url, &key, &ctx);
    wait_for_preview(&mut market, &key, &ctx);
    assert_eq!(services.count_requests(&preview_url), 3);
    assert_eq!(
        fs::read(preview_cache_path(&dir.join("cache"), &key)).expect("retained cache"),
        green_png
    );
    let _ = fs::remove_dir_all(&dir);
}

#[allow(clippy::expect_used)]
fn wait_for_stats(market: &mut MarketplaceState, ctx: &egui::Context) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while market.is_loading_stats() {
        market.poll(ctx);
        assert!(std::time::Instant::now() < deadline, "stats timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[allow(clippy::expect_used)]
fn community_stats_parses_and_cache_round_trips() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc-market-stats-cache-{stamp}"));
    assert!(read_cached_stats(&dir).is_none());

    let raw = br#"{
        "schema_version": 1,
        "generated_at": "2026-12-30T06:00:00+00:00",
        "release_tag": "packs-dist",
        "app": {
            "repo": "FloranceYeh/Filide-Fluctus-Cursor",
            "total_downloads": 1234,
            "latest_tag": "v2.3.0",
            "latest_downloads": 321,
            "by_release": { "v2.3.0": 321, "v2.2.0": 913 }
        },
        "packs": {
            "cursor-packs/linnin233-submission": {
                "downloads": 88,
                "archived_downloads": 20,
                "current_version": "1.0.1",
                "current_asset": "linnin233-submission-1.0.1.ffcpack",
                "asset_sha256": "abc123",
                "by_asset": { "linnin233-submission-1.0.1.ffcpack": 68 }
            }
        }
    }"#;
    assert!(write_cached_stats(&dir, raw).is_ok());
    let loaded = read_cached_stats(&dir).expect("cached stats");
    assert_eq!(loaded.app_total_downloads(), Some(1234));
    let entry: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "cursor",
        "name": "Naiwa",
        "version": "1.0.1",
        "directory": "cursor-packs/linnin233-submission",
    }))
    .expect("entry");
    assert_eq!(loaded.pack_downloads(&entry), Some(88));

    let _ = fs::write(dir.join("stats.json"), b"{bad json");
    assert!(read_cached_stats(&dir).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::expect_used)]
fn release_asset_filename_matches_community_sync_convention() {
    // Same cross-language vectors as scripts/test_sync_stats.py.
    assert_eq!(
        sanitize_release_asset_token("linnin233-pingu-noot-noot").as_deref(),
        Some("linnin233-pingu-noot-noot")
    );
    assert_eq!(
        sanitize_release_asset_token("  foo..bar / baz@1  ").as_deref(),
        Some("foo.bar-baz-1")
    );
    assert_eq!(
        sanitize_release_asset_token("...--a__b--...").as_deref(),
        Some("a__b")
    );
    assert_eq!(
        sanitize_release_asset_token("1.2.3-beta.1").as_deref(),
        Some("1.2.3-beta.1")
    );
    assert_eq!(sanitize_release_asset_token("   "), None);
    assert_eq!(sanitize_release_asset_token("...---..."), None);

    let cursor: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "cursor",
        "name": "Naiwa",
        "version": "1.0.1",
        "directory": "cursor-packs/linnin233-submission",
        "file": "cursor-packs/linnin233-submission/naiwa.ffcpack",
        "sha256": "aaaa",
    }))
    .expect("cursor");
    assert_eq!(
        cursor.release_asset_filename().as_deref(),
        Some("linnin233-submission-1.0.1.ffcpack")
    );

    let motion: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "motion",
        "name": "Neon",
        "version": "v2.0.0",
        "directory": "motion-packs/floranceyeh-neon-overdrive",
    }))
    .expect("motion");
    assert_eq!(
        motion.release_asset_filename().as_deref(),
        Some("floranceyeh-neon-overdrive-2.0.0.ffmpack")
    );

    let prefixed_word: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "motion",
        "name": "Prefixed",
        "version": "version 1.2",
        "directory": "motion-packs/test-pack",
    }))
    .expect("prefixed");
    assert_eq!(
        prefixed_word.release_asset_filename().as_deref(),
        Some("test-pack-version-1.2.ffmpack")
    );

    let external: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "cursor",
        "name": "External",
        "version": "1.0.0",
        "directory": "cursor-packs/external",
        "download_url": "https://example.test/pack.ffcpack",
    }))
    .expect("external");
    assert_eq!(external.release_asset_filename(), None);
    assert_eq!(external.resolved_release_download_url(None), None);

    // Unsafe `current_asset` or mismatched sha256 in stats.json falls back to deterministic name.
    let unsafe_stats: CommunityStats = serde_json::from_value(serde_json::json!({
        "packs": {
            "cursor-packs/linnin233-submission": {
                "downloads": 10,
                "current_version": "1.0.1",
                "current_asset": "../evil.ffcpack",
                "asset_sha256": "aaaa"
            }
        }
    }))
    .expect("unsafe stats");
    assert_eq!(
        cursor
            .resolved_release_download_url(Some(&unsafe_stats))
            .as_deref(),
        Some("https://github.com/FloranceYeh/Fluctus-Community-Packs/releases/download/packs-dist/linnin233-submission-1.0.1.ffcpack")
    );

    let mismatch_stats: CommunityStats = serde_json::from_value(serde_json::json!({
        "packs": {
            "cursor-packs/linnin233-submission": {
                "downloads": 10,
                "current_version": "1.0.1",
                "current_asset": "custom-alt-1.0.1.ffcpack",
                "asset_sha256": "bbbb"
            }
        }
    }))
    .expect("mismatch stats");
    assert_eq!(
        cursor
            .resolved_release_download_url(Some(&mismatch_stats))
            .as_deref(),
        Some("https://github.com/FloranceYeh/Fluctus-Community-Packs/releases/download/packs-dist/linnin233-submission-1.0.1.ffcpack")
    );

    let valid_stats: CommunityStats = serde_json::from_value(serde_json::json!({
        "packs": {
            "cursor-packs/linnin233-submission": {
                "downloads": 10,
                "current_version": "1.0.1",
                "current_asset": "custom-alt-1.0.1.ffcpack",
                "asset_sha256": "AAAA"
            }
        }
    }))
    .expect("valid stats");
    assert_eq!(
        cursor
            .resolved_release_download_url(Some(&valid_stats))
            .as_deref(),
        Some("https://github.com/FloranceYeh/Fluctus-Community-Packs/releases/download/packs-dist/custom-alt-1.0.1.ffcpack")
    );
}

#[test]
#[allow(clippy::expect_used)]
fn download_pack_bytes_prefers_release_and_falls_back_on_missing_or_stale_asset() {
    let valid_bytes = include_bytes!("../../../../assets/packs/fluctus-extra.ffmpack").to_vec();
    let stale_bytes = b"{stale}".to_vec();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc-market-dl-fallback-{stamp}"));

    let entry: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "motion",
        "name": "Fluctus Extra",
        "version": "1.1.0",
        "directory": "motion-packs/floranceyeh-fluctus-extra",
        "file": "motion-packs/floranceyeh-fluctus-extra/fluctus-extra.ffmpack",
        "size_bytes": valid_bytes.len(),
        "sha256": sha256_hex(&valid_bytes),
    }))
    .expect("entry");
    let release_url = entry
        .resolved_release_download_url(None)
        .expect("release url");
    let raw_url = entry.resolved_download_url().expect("raw url");

    // Case 1: Release asset present and valid -> only Release URL is requested.
    let s1 = MutableHttpServices::new(dir.clone());
    s1.set_response(&release_url, valid_bytes.clone());
    s1.set_response(&raw_url, valid_bytes.clone());
    let got1 = download_pack_bytes(&s1, &entry, Some(&release_url)).expect("case 1");
    assert_eq!(got1, valid_bytes);
    assert_eq!(s1.count_requests(&release_url), 1);
    assert_eq!(s1.count_requests(&raw_url), 0);

    // Case 2: Release asset missing -> transparently falls back to raw URL.
    let s2 = MutableHttpServices::new(dir.clone());
    s2.set_response(&raw_url, valid_bytes.clone());
    let got2 = download_pack_bytes(&s2, &entry, Some(&release_url)).expect("case 2");
    assert_eq!(got2, valid_bytes);
    assert_eq!(s2.count_requests(&release_url), 1);
    assert_eq!(s2.count_requests(&raw_url), 1);

    // Case 3: Release asset returns stale bytes (integrity mismatch) -> falls back to raw URL.
    let s3 = MutableHttpServices::new(dir.clone());
    s3.set_response(&release_url, stale_bytes);
    s3.set_response(&raw_url, valid_bytes.clone());
    let got3 = download_pack_bytes(&s3, &entry, Some(&release_url)).expect("case 3");
    assert_eq!(got3, valid_bytes);
    assert_eq!(s3.count_requests(&release_url), 1);
    assert_eq!(s3.count_requests(&raw_url), 1);

    // Case 4: Custom external download_url bypasses Release entirely.
    let custom_url = "https://example.test/custom.ffmpack";
    let custom_entry = CommunityPackEntry {
        download_url: Some(custom_url.to_owned()),
        ..entry
    };
    let s4 = MutableHttpServices::new(dir);
    s4.set_response(custom_url, valid_bytes.clone());
    let got4 = download_pack_bytes(
        &s4,
        &custom_entry,
        custom_entry.resolved_release_download_url(None).as_deref(),
    )
    .expect("case 4");
    assert_eq!(got4, valid_bytes);
    assert_eq!(s4.count_requests(custom_url), 1);
    assert_eq!(s4.count_requests(&release_url), 0);
}

#[test]
#[allow(clippy::expect_used)]
fn stats_refresh_worker_caches_and_fails_silently() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc-market-stats-worker-{stamp}"));
    let stats_bytes = serde_json::json!({
        "schema_version": 1,
        "generated_at": "2026-12-30T06:00:00Z",
        "release_tag": "packs-dist",
        "app": {
            "repo": "FloranceYeh/Filide-Fluctus-Cursor",
            "total_downloads": 500,
            "latest_tag": "v2.3.0",
            "latest_downloads": 120,
            "by_release": { "v2.3.0": 120 }
        },
        "packs": {
            "cursor-packs/a": { "downloads": 77 }
        }
    })
    .to_string()
    .into_bytes();

    let services = Arc::new(MutableHttpServices::new(dir.clone()));
    services.set_response(DEFAULT_STATS_URL, stats_bytes.clone());
    let mut market = MarketplaceState::new(services.clone());
    let ctx = egui::Context::default();
    market.request_stats_refresh(&ctx);
    wait_for_stats(&mut market, &ctx);
    assert_eq!(market.last_error(), None);
    assert_eq!(
        market.stats().and_then(|s| s.app_total_downloads()),
        Some(500)
    );
    assert_eq!(
        fs::read(dir.join("cache/stats.json")).expect("cached stats"),
        stats_bytes
    );

    // Subsequent failure must be silent and retain previous stats.
    services.remove_response(DEFAULT_STATS_URL);
    market.request_stats_refresh(&ctx);
    wait_for_stats(&mut market, &ctx);
    assert_eq!(market.last_error(), None);
    assert_eq!(
        market.stats().and_then(|s| s.app_total_downloads()),
        Some(500)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::expect_used)]
fn sort_entries_orders_by_downloads_descending_with_stable_tiebreak() {
    let make = |name: &str, dir: &str| -> CommunityPackEntry {
        serde_json::from_value(serde_json::json!({
            "type": "cursor",
            "name": name,
            "version": "1.0.0",
            "directory": dir,
        }))
        .expect("entry")
    };
    let mut entries = vec![
        make("Gamma", "cursor-packs/gamma"),
        make("Beta", "cursor-packs/beta"),
        make("Alpha", "cursor-packs/alpha"),
        make("Delta", "cursor-packs/delta"),
    ];
    let stats: CommunityStats = serde_json::from_value(serde_json::json!({
        "packs": {
            "cursor-packs/gamma": { "downloads": 50 },
            "cursor-packs/beta": { "downloads": 50 },
            "cursor-packs/delta": { "downloads": 120 }
        }
    }))
    .expect("stats");

    sort_entries(&mut entries, MarketSort::Default, Some(&stats));
    assert_eq!(
        entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["Gamma", "Beta", "Alpha", "Delta"]
    );

    sort_entries(&mut entries, MarketSort::Downloads, Some(&stats));
    assert_eq!(
        entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["Delta", "Beta", "Gamma", "Alpha"]
    );
}

#[test]
fn format_download_count_groups_thousands() {
    assert_eq!(format_download_count(0), "0");
    assert_eq!(format_download_count(42), "42");
    assert_eq!(format_download_count(999), "999");
    assert_eq!(format_download_count(1_234), "1,234");
    assert_eq!(format_download_count(1_234_567), "1,234,567");
}

#[test]
fn is_newer_version_compares_semver_and_rejects_downgrades() {
    assert!(is_newer_version("4.0.1", "4.0.0"));
    assert!(is_newer_version("v2.0", "1.9.9"));
    assert!(is_newer_version("1.2.0", "1.1.9"));
    assert!(!is_newer_version("1.0.0", "1.0.0"));
    assert!(!is_newer_version("v1.0.0", "1.0.0"));
    // Local newer build must never be flagged as outdated.
    assert!(!is_newer_version("4.0.0", "4.0.1"));
    assert!(!is_newer_version("1.9.9", "2.0.0"));
    // Empty remote version never triggers an update.
    assert!(!is_newer_version("", "1.0.0"));
    // Non-semver fallback checks normalized inequality.
    assert!(is_newer_version("nightly-2", "nightly-1"));
    assert!(!is_newer_version("nightly-1", "nightly-1"));
}

#[test]
#[allow(clippy::expect_used)]
fn request_update_all_queues_updates_with_preserve_activation_and_deduplicates() {
    use crate::test_services::TestServices;
    use std::sync::Arc;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc_market_update_all_{stamp}"));
    let _ = fs::remove_dir_all(&dir);
    let mut mock = TestServices::new(dir.clone());
    let mut entries = Vec::new();
    for idx in 0..4 {
        let pack_json = serde_json::json!({
            "format_version": 2,
            "name": format!("Batch Pack {idx}"),
            "version": "2.0.0",
            "motions": [{
                "id": format!("batch-move-{idx}"),
                "name": "Move",
                "applies_to": ["move"],
                "channels": { "translate_along": { "keys": [[0.0, 0.0], [0.5, 2.0], [1.0, 0.0]] } }
            }]
        })
        .to_string()
        .into_bytes();
        let url = format!("https://example.test/batch-{idx}.ffmpack");
        let entry: CommunityPackEntry = serde_json::from_value(serde_json::json!({
            "type": "motion",
            "name": format!("Batch Pack {idx}"),
            "version": "2.0.0",
            "directory": format!("motion-packs/test-batch-{idx}"),
            "file": format!("motion-packs/test-batch-{idx}/batch-{idx}.ffmpack"),
            "size_bytes": pack_json.len(),
            "sha256": sha256_hex(&pack_json),
            "download_url": url,
        }))
        .expect("entry");
        mock.responses.insert(url, pack_json);
        entries.push(entry);
    }

    let mut market = MarketplaceState::new(Arc::new(mock));
    let ctx = egui::Context::default();
    let packs_dir = dir.join("packs");

    // Enqueue 4 packs plus 1 duplicate to verify deduplication and queueing past MAX_CONCURRENT_INSTALLS.
    let mut with_dup = entries.clone();
    with_dup.push(entries[0].clone());
    assert_eq!(
        market.request_update_all(with_dup, packs_dir.clone(), &ctx),
        4
    );
    assert_eq!(market.active_install_count(), 4);
    assert_eq!(
        market.request_update_all(entries.clone(), packs_dir, &ctx),
        0
    );

    let mut outcomes = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while market.active_install_count() > 0 {
        outcomes.extend(market.poll(&ctx));
        assert!(
            std::time::Instant::now() < deadline,
            "batch update queue timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(outcomes.len(), 4);
    assert!(outcomes.iter().all(|o| o.preserve_activation));
    assert!(outcomes.iter().all(|o| o.path.exists()));
    let _ = fs::remove_dir_all(&dir);
}
