//! Exercise the regular binary, where cfg(test) does not enable Windows-only helpers.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::process::Command;

fn app() -> Command {
    Command::new(env!("CARGO_BIN_EXE_Filide-Fluctus-Cursor"))
}

#[test]
fn reports_backend_stage_and_cursor_capability() -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let cases = [("", "MacOs")];
    #[cfg(target_os = "linux")]
    let cases = [
        ("x11", "LinuxX11"),
        ("wayland", "LinuxWayland"),
        ("", "LinuxUnknown"),
    ];
    for (session, backend) in cases {
        let output = app()
            .env("XDG_SESSION_TYPE", session)
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .arg("--capabilities")
            .output()?;
        assert!(output.status.success(), "{output:?}");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(report.contains(backend), "{report}");
        #[cfg(target_os = "macos")]
        {
            assert!(report.contains("NativeRuntimeExperimental"), "{report}");
            assert!(report.contains("cursor_overlay: true"), "{report}");
        }
        #[cfg(target_os = "linux")]
        {
            assert!(report.contains("NativeRuntimePlanned"), "{report}");
            assert!(report.contains("cursor_overlay: false"), "{report}");
        }
    }
    Ok(())
}

#[test]
fn once_fails_with_guidance_when_the_native_backend_is_unavailable() -> std::io::Result<()> {
    let output = app().arg("--once").output()?;
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("--gui") && message.contains("--capabilities"),
        "{message}"
    );
    Ok(())
}
