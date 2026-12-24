use std::fs;
use std::path::Path;

use anyhow::Result;
use cursor_core::Config;

pub fn load_or_default(path: impl AsRef<Path>) -> Result<Config> {
    let p = path.as_ref();
    if !p.exists() {
        return Ok(Config::default());
    }
    let raw = fs::read_to_string(p)?;
    Ok(serde_json::from_str(&raw)?)
}
