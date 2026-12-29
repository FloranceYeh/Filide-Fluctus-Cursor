#[cfg(target_os = "linux")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--hyprland") {
        if let Err(error) = cursor_kwin_engine::engine::hyprland::run() {
            eprintln!("[fluctuscursor-hyprland] {error:#}");
            std::process::exit(1);
        }
        return;
    }
    let args = match cursor_kwin_engine::engine::parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("[fluctuscursor-engine] {error:#}");
            std::process::exit(2);
        }
    };
    if let Err(error) = cursor_kwin_engine::engine::run(args) {
        eprintln!("[fluctuscursor-engine] fatal: {error:#}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("[fluctuscursor-engine] the KWin effect engine is only supported on Linux");
    std::process::exit(1);
}
