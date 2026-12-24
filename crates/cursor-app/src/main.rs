mod logging;
mod runtime;
mod settings;
mod tray;

use anyhow::Result;
use cursor_platform_win::single_instance::SingleInstanceGuard;

fn main() -> Result<()> {
    logging::init();
    let _instance = SingleInstanceGuard::acquire("Local\\FilideFluctusCursor")?;
    let config = settings::load_or_default("default-config.json")?;
    tracing::info!(?config.theme, max_fps = config.max_fps, "starting Filide-Fluctus-Cursor");

    let mut rt = runtime::AppRuntime::new(config);
    rt.step(0.0, 1.0 / 120.0)?;
    Ok(())
}
