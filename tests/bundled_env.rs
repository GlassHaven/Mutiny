#![cfg(unix)]
//! Standalone integration test for bundled-runtime (AppImage / Nix) child-PTY
//! environment scrubbing. Kept in its own test binary because it mutates
//! process-wide environment variables, matching `tests/shell_integration.rs`.

use std::time::{Duration, Instant};

use mutiny::engine::{GridSize, PaneEngine};

#[test]
fn child_pty_restores_host_env_while_parent_keeps_bundled_env() {
    // Simulate an AppRun wrapper that injected bundled GTK/loader paths after
    // recording the original host environment.
    unsafe {
        std::env::set_var("LD_LIBRARY_PATH", "/tmp/mutiny-fake-appdir/usr/lib");
        std::env::set_var("MUTINY_HOST_UNSET_LD_LIBRARY_PATH", "1");

        std::env::set_var(
            "GDK_PIXBUF_MODULE_FILE",
            "/tmp/mutiny-fake-appdir/loaders.cache",
        );
        std::env::set_var("MUTINY_HOST_UNSET_GDK_PIXBUF_MODULE_FILE", "1");

        std::env::set_var(
            "XDG_DATA_DIRS",
            "/tmp/mutiny-fake-appdir/usr/share:/usr/share",
        );
        std::env::set_var("MUTINY_HOST_SET_XDG_DATA_DIRS", "1");
        std::env::set_var("MUTINY_HOST_VAL_XDG_DATA_DIRS", "/host/share:/usr/share");

        std::env::set_var("SNAP", "/snap/mutiny/current");
        std::env::set_var("MUTINY_HOST_UNSET_SNAP", "1");
        std::env::set_var("SNAP_NAME", "mutiny");
        std::env::set_var("MUTINY_HOST_UNSET_SNAP_NAME", "1");
    }

    let mut engine = PaneEngine::spawn_pty(
        GridSize {
            cols: 120,
            rows: 24,
            cell_width_px: 8,
            cell_height_px: 16,
        },
        None,
        Some((
            String::from("/bin/sh"),
            vec![
                String::from("-c"),
                String::from(
                    "printf 'ENVCHECK LD=%s PIX=%s XDG=%s SNAP=%s SNAME=%s MARK=%s\\n' \
                     \"${LD_LIBRARY_PATH-__UNSET__}\" \
                     \"${GDK_PIXBUF_MODULE_FILE-__UNSET__}\" \
                     \"${XDG_DATA_DIRS-__UNSET__}\" \
                     \"${SNAP-__UNSET__}\" \
                     \"${SNAP_NAME-__UNSET__}\" \
                     \"${MUTINY_HOST_UNSET_LD_LIBRARY_PATH-__CLEAN__}\"; sleep 0.2",
                ),
            ],
        )),
        1,
        1_000,
    )
    .expect("spawn_pty");

    // Parent process must retain its bundled runtime paths for lazy GTK loads.
    assert_eq!(
        std::env::var("LD_LIBRARY_PATH").as_deref(),
        Ok("/tmp/mutiny-fake-appdir/usr/lib")
    );
    assert_eq!(
        std::env::var("GDK_PIXBUF_MODULE_FILE").as_deref(),
        Ok("/tmp/mutiny-fake-appdir/loaders.cache")
    );
    assert_eq!(
        std::env::var("XDG_DATA_DIRS").as_deref(),
        Ok("/tmp/mutiny-fake-appdir/usr/share:/usr/share")
    );
    assert_eq!(std::env::var("SNAP").as_deref(), Ok("/snap/mutiny/current"));

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut screen = String::new();
    while Instant::now() < deadline {
        let _ = engine.drain_pty();
        screen = engine.screen_text();
        if screen.contains("ENVCHECK ") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    assert!(
        screen.contains(
            "ENVCHECK LD=__UNSET__ PIX=__UNSET__ XDG=/host/share:/usr/share SNAP=__UNSET__ SNAME=__UNSET__ MARK=__CLEAN__"
        ),
        "child PTY did not receive scrubbed host environment; screen was:\n{screen}"
    );
}
