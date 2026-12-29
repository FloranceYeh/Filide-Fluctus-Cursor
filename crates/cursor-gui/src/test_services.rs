//! Deterministic services for testing shared UI and workers without an OS backend.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use cursor_platform::{
    AppPaths, FileDialogKind, PlatformCapabilities, PlatformDiagnostics, PlatformServices,
    ServiceError,
};

#[derive(Debug)]
pub(crate) struct TestServices {
    pub root: PathBuf,
    pub responses: HashMap<String, Vec<u8>>,
    pub requests: Mutex<Vec<(String, usize)>>,
    pub fail_dialog: bool,
    pub static_cursor_install: bool,
    pub cursor_base_size: Option<u32>,
}

impl TestServices {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            responses: HashMap::new(),
            requests: Mutex::new(Vec::new()),
            fail_dialog: false,
            static_cursor_install: false,
            cursor_base_size: None,
        }
    }
}

impl PlatformServices for TestServices {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            https: true,
            file_dialogs: true,
            in_app_update: true,
            static_cursor_install: self.static_cursor_install,
            ..Default::default()
        }
    }
    fn paths(&self) -> AppPaths {
        AppPaths {
            config_dir: self.root.clone(),
            cache_dir: self.root.join("cache"),
            log_dir: self.root.join("logs"),
        }
    }
    fn diagnostics(&self) -> PlatformDiagnostics {
        PlatformDiagnostics {
            os_version: "test backend".into(),
            elevated: None,
            system_dpi: None,
        }
    }
    fn http_get_bytes(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, ServiceError> {
        self.requests
            .lock()
            .map_err(|_| ServiceError::Unsupported("test lock"))?
            .push((url.to_owned(), max_bytes));
        let bytes = self
            .responses
            .get(url)
            .ok_or(ServiceError::Unsupported("test URL"))?;
        if bytes.len() > max_bytes {
            return Err(ServiceError::Unsupported("response exceeds limit"));
        }
        Ok(bytes.clone())
    }
    fn pick_file(&self, _: FileDialogKind) -> Result<Option<PathBuf>, ServiceError> {
        if self.fail_dialog {
            Err(ServiceError::Unsupported("test file dialog"))
        } else {
            Ok(None)
        }
    }
    fn open_folder(&self, _: &Path) -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported("test folder"))
    }
    fn system_cursor_base_size(&self) -> Option<u32> {
        self.cursor_base_size
    }
}
