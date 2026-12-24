mod logging;
mod runtime;
mod settings;
mod tray;

use std::path::PathBuf;

use anyhow::Result;
use cursor_platform_win::single_instance::SingleInstanceGuard;

fn main() -> Result<()> {
    logging::init();
    let _instance = SingleInstanceGuard::acquire("Local\\FilideFluctusCursor")?;
    let config_path = PathBuf::from("default-config.json");
    let config = settings::load_or_default(&config_path)?;
    tracing::info!(?config.theme, max_fps = config.max_fps, "starting Filide-Fluctus-Cursor");

    let mut rt = runtime::AppRuntime::new(config, config_path)?;
    let run_once = std::env::args().any(|arg| arg == "--once");
    if run_once {
        let _ = rt.step(0.0, 1.0 / 120.0)?;
    } else {
        rt.run_loop()?;
    }
    Ok(())
}
