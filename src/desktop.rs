//! Application icon and desktop entry.
//!
//! The icon assets are embedded with `include_bytes!`, so the binary is
//! self-contained the same way the shell-integration snippets are: a fresh
//! build shows its icon without anyone running an installer first, and
//! `mutiny install-desktop` writes the same bytes into the user's hicolor theme
//! and applications directory.
//!
//! Motif and palette follow the Haven sibling icon: a flat white silhouette on
//! deep navy, plain geometric fills, no gradients or filters. See
//! `assets/icon/dev.mutiny.Terminal.svg` for the design notes.

use std::io;
use std::path::{Path, PathBuf};

/// The stable identifier from VISION. Also the GTK application id, the icon
/// name, and the desktop file's basename, so the three cannot drift.
pub const APP_ID: &str = "dev.mutiny.Terminal";

/// Runtime overlay icon shown while an agent is driving the terminal. Same
/// geometry as the idle icon; the plate turns blue and the eyes glow red. The
/// installed `.desktop` keeps `APP_ID`, so the launcher never looks active.
pub const AGENT_ICON_NAME: &str = "dev.mutiny.Terminal.Agent";

/// Raster sizes shipped in the hicolor theme. 16 is the one that matters most:
/// it is what a taskbar and a window titlebar actually use.
pub const ICON_SIZES: [u32; 7] = [16, 32, 48, 64, 128, 256, 512];

pub const ICON_SVG: &[u8] = include_bytes!("../assets/icon/dev.mutiny.Terminal.svg");
pub const AGENT_ICON_SVG: &[u8] = include_bytes!("../assets/icon/dev.mutiny.Terminal.Agent.svg");

const PNG_16: &[u8] = include_bytes!("../assets/icon/hicolor/16x16/apps/dev.mutiny.Terminal.png");
const PNG_32: &[u8] = include_bytes!("../assets/icon/hicolor/32x32/apps/dev.mutiny.Terminal.png");
const PNG_48: &[u8] = include_bytes!("../assets/icon/hicolor/48x48/apps/dev.mutiny.Terminal.png");
const PNG_64: &[u8] = include_bytes!("../assets/icon/hicolor/64x64/apps/dev.mutiny.Terminal.png");
const PNG_128: &[u8] =
    include_bytes!("../assets/icon/hicolor/128x128/apps/dev.mutiny.Terminal.png");
const PNG_256: &[u8] =
    include_bytes!("../assets/icon/hicolor/256x256/apps/dev.mutiny.Terminal.png");
const PNG_512: &[u8] =
    include_bytes!("../assets/icon/hicolor/512x512/apps/dev.mutiny.Terminal.png");

const AGENT_16: &[u8] =
    include_bytes!("../assets/icon/hicolor/16x16/apps/dev.mutiny.Terminal.Agent.png");
const AGENT_32: &[u8] =
    include_bytes!("../assets/icon/hicolor/32x32/apps/dev.mutiny.Terminal.Agent.png");
const AGENT_48: &[u8] =
    include_bytes!("../assets/icon/hicolor/48x48/apps/dev.mutiny.Terminal.Agent.png");
const AGENT_64: &[u8] =
    include_bytes!("../assets/icon/hicolor/64x64/apps/dev.mutiny.Terminal.Agent.png");
const AGENT_128: &[u8] =
    include_bytes!("../assets/icon/hicolor/128x128/apps/dev.mutiny.Terminal.Agent.png");
const AGENT_256: &[u8] =
    include_bytes!("../assets/icon/hicolor/256x256/apps/dev.mutiny.Terminal.Agent.png");
const AGENT_512: &[u8] =
    include_bytes!("../assets/icon/hicolor/512x512/apps/dev.mutiny.Terminal.Agent.png");

fn agent_png_for(size: u32) -> Option<&'static [u8]> {
    match size {
        16 => Some(AGENT_16),
        32 => Some(AGENT_32),
        48 => Some(AGENT_48),
        64 => Some(AGENT_64),
        128 => Some(AGENT_128),
        256 => Some(AGENT_256),
        512 => Some(AGENT_512),
        _ => None,
    }
}

fn png_for(size: u32) -> Option<&'static [u8]> {
    match size {
        16 => Some(PNG_16),
        32 => Some(PNG_32),
        48 => Some(PNG_48),
        64 => Some(PNG_64),
        128 => Some(PNG_128),
        256 => Some(PNG_256),
        512 => Some(PNG_512),
        _ => None,
    }
}

/// `$XDG_DATA_HOME`, falling back to `~/.local/share`.
pub fn data_home() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_DATA_HOME")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    let home = crate::sys::user_home_dir().unwrap_or_else(|| String::from("."));
    PathBuf::from(home).join(".local").join("share")
}

fn cache_home() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_CACHE_HOME")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    let home = crate::sys::user_home_dir().unwrap_or_else(|| String::from("."));
    PathBuf::from(home).join(".cache")
}

/// Relative hicolor path for a raster size.
pub fn hicolor_png_rel(size: u32) -> PathBuf {
    hicolor_png_rel_named(size, APP_ID)
}

pub fn hicolor_png_rel_named(size: u32, name: &str) -> PathBuf {
    PathBuf::from("icons")
        .join("hicolor")
        .join(format!("{size}x{size}"))
        .join("apps")
        .join(format!("{name}.png"))
}

pub fn hicolor_svg_rel() -> PathBuf {
    hicolor_svg_rel_named(APP_ID)
}

pub fn hicolor_svg_rel_named(name: &str) -> PathBuf {
    PathBuf::from("icons")
        .join("hicolor")
        .join("scalable")
        .join("apps")
        .join(format!("{name}.svg"))
}

pub fn desktop_rel() -> PathBuf {
    PathBuf::from("applications").join(format!("{APP_ID}.desktop"))
}

/// The freedesktop entry. `StartupWMClass` matches the GTK application id so a
/// running window is associated with this launcher rather than spawning a
/// second, iconless taskbar entry.
pub fn desktop_entry(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Mutiny\n\
         GenericName=Terminal\n\
         Comment=Terminal for humans and agents, on the same panes\n\
         Exec={exec}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=System;TerminalEmulator;\n\
         Keywords=terminal;shell;console;tmux;agent;\n\
         StartupNotify=true\n\
         StartupWMClass={APP_ID}\n",
        exec = exec.display()
    )
}

/// Writes a file only when its contents differ, so repeated startups and
/// installs do not churn mtimes (which would make icon caches rebuild).
fn write_if_changed(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    if let Ok(existing) = std::fs::read(path)
        && existing == bytes
    {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(true)
}

/// Writes every icon into `root` in hicolor layout. Returns the paths written.
pub fn write_icons(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for size in ICON_SIZES {
        let Some(bytes) = png_for(size) else { continue };
        let path = root.join(hicolor_png_rel(size));
        if write_if_changed(&path, bytes)? {
            written.push(path);
        }
    }
    for size in ICON_SIZES {
        let Some(bytes) = agent_png_for(size) else {
            continue;
        };
        let path = root.join(hicolor_png_rel_named(size, AGENT_ICON_NAME));
        if write_if_changed(&path, bytes)? {
            written.push(path);
        }
    }
    for (rel, bytes) in [
        (hicolor_svg_rel(), ICON_SVG),
        (hicolor_svg_rel_named(AGENT_ICON_NAME), AGENT_ICON_SVG),
    ] {
        let path = root.join(rel);
        if write_if_changed(&path, bytes)? {
            written.push(path);
        }
    }
    Ok(written)
}

/// A private hicolor tree holding the embedded icons, for the GTK icon theme to
/// search. This is what makes the icon appear from a plain `cargo run` without
/// installing anything into the user's directories.
pub fn ensure_icon_search_path() -> io::Result<PathBuf> {
    let root = cache_home().join("mutiny").join("icons");
    // write_icons expects the data-home layout (icons/hicolor/...), so give it
    // a root whose child is already named icons.
    let base = root.parent().map(Path::to_path_buf).unwrap_or(root.clone());
    write_icons(&base)?;
    Ok(root)
}

/// What an install did, for the CLI to report.
#[derive(Debug, Default)]
pub struct InstallReport {
    pub icons: Vec<PathBuf>,
    pub desktop: Option<PathBuf>,
}

/// Resolves the launcher executable path for `mutiny install-desktop`. When
/// invoked from inside a mounted AppImage, `APPIMAGE` holds the persistent
/// outer `.AppImage` file whereas `current_exe()` points into the temporary
/// `/tmp/.mount_*` directory (or bundled `ld-linux`), so `APPIMAGE` wins.
pub fn resolve_install_exec(appimage_env: Option<&std::ffi::OsStr>) -> io::Result<PathBuf> {
    if let Some(raw) = appimage_env
        && !raw.is_empty()
    {
        return Ok(PathBuf::from(raw));
    }
    std::env::current_exe()
}

/// Installs the icons and the desktop entry under the user's data home (or
/// `~/Applications/Mutiny.app` on macOS). Idempotent: unchanged files are left
/// alone.
pub fn install() -> io::Result<InstallReport> {
    let appimage = std::env::var_os("APPIMAGE");
    let exec = resolve_install_exec(appimage.as_deref())?;
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| String::from("."));
        let apps_dir = PathBuf::from(home).join("Applications");
        return install_macos_app(&apps_dir, &exec);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let root = data_home();
        install_into(&root, &exec)
    }
}

/// Builds a valid Apple `.icns` icon container from the embedded 128, 256, and
/// 512 px PNG assets (`ic07`, `ic08`, `ic09` atoms, supported by macOS 10.7+).
pub fn build_icns_bytes() -> Vec<u8> {
    let chunks: [(&[u8; 4], &[u8]); 3] =
        [(b"ic07", PNG_128), (b"ic08", PNG_256), (b"ic09", PNG_512)];
    let total_len: u32 = 8 + chunks
        .iter()
        .map(|(_, data)| 8 + data.len() as u32)
        .sum::<u32>();
    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&total_len.to_be_bytes());
    for (tag, data) in chunks {
        let atom_len = 8 + data.len() as u32;
        out.extend_from_slice(tag);
        out.extend_from_slice(&atom_len.to_be_bytes());
        out.extend_from_slice(data);
    }
    out
}

/// Builds a valid Windows `.ico` icon container from the embedded 16, 32, 48,
/// 64, and 256 px PNG frames (PNG-in-ICO format, supported since Windows Vista).
pub fn build_ico_bytes() -> Vec<u8> {
    let frames: [(u8, &[u8]); 5] = [
        (16, PNG_16),
        (32, PNG_32),
        (48, PNG_48),
        (64, PNG_64),
        (0, PNG_256), // 0 encodes 256 px in ICONDIRENTRY
    ];
    let count = frames.len() as u16;
    let header_len = 6 + (frames.len() * 16);
    let total_len = header_len + frames.iter().map(|(_, b)| b.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = header_len as u32;
    for (dim, data) in frames {
        let size = data.len() as u32;
        out.push(dim); // width
        out.push(dim); // height
        out.push(0); // palette colors
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // color planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += size;
    }
    for (_, data) in frames {
        out.extend_from_slice(data);
    }
    out
}

/// Generates macOS `Contents/Info.plist` for `Mutiny.app`.
pub fn macos_info_plist(version: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>CFBundleDevelopmentRegion</key>\n\
           <string>en</string>\n\
           <key>CFBundleDisplayName</key>\n\
           <string>Mutiny</string>\n\
           <key>CFBundleExecutable</key>\n\
           <string>mutiny</string>\n\
           <key>CFBundleIconFile</key>\n\
           <string>Mutiny.icns</string>\n\
           <key>CFBundleIdentifier</key>\n\
           <string>{APP_ID}</string>\n\
           <key>CFBundleInfoDictionaryVersion</key>\n\
           <string>6.0</string>\n\
           <key>CFBundleName</key>\n\
           <string>Mutiny</string>\n\
           <key>CFBundlePackageType</key>\n\
           <string>APPL</string>\n\
           <key>CFBundleShortVersionString</key>\n\
           <string>{version}</string>\n\
           <key>CFBundleVersion</key>\n\
           <string>{version}</string>\n\
           <key>NSHighResolutionCapable</key>\n\
           <true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// Stages a macOS `Mutiny.app` bundle under `applications_dir` (for example
/// `~/Applications` or a `.dmg` staging directory).
pub fn install_macos_app(applications_dir: &Path, exec_src: &Path) -> io::Result<InstallReport> {
    let app_dir = applications_dir.join("Mutiny.app").join("Contents");
    let macos_dir = app_dir.join("MacOS");
    let res_dir = app_dir.join("Resources");
    std::fs::create_dir_all(&macos_dir)?;
    std::fs::create_dir_all(&res_dir)?;

    let mut icons = write_icons(&res_dir.join("share"))?;
    let icns_path = res_dir.join("Mutiny.icns");
    if write_if_changed(&icns_path, &build_icns_bytes())? {
        icons.push(icns_path);
    }

    let bin_dest = macos_dir.join("mutiny");
    let bin_bytes = std::fs::read(exec_src)?;
    let _ = write_if_changed(&bin_dest, &bin_bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin_dest, std::fs::Permissions::from_mode(0o755))?;
    }

    let plist_path = app_dir.join("Info.plist");
    let plist = macos_info_plist(env!("CARGO_PKG_VERSION"));
    let changed = write_if_changed(&plist_path, plist.as_bytes())?;
    Ok(InstallReport {
        icons,
        desktop: if changed {
            Some(applications_dir.join("Mutiny.app"))
        } else {
            None
        },
    })
}

/// Installs the icons and the desktop entry under an explicit `share` root
/// (for example `$STAGE/usr/share` in `.deb`, `.rpm`, `PKGBUILD`, or `AppDir`)
/// with an explicit `Exec=` binary path.
pub fn install_into(root: &Path, exec: &Path) -> io::Result<InstallReport> {
    let icons = write_icons(root)?;
    let desktop_path = root.join(desktop_rel());
    let entry = desktop_entry(exec);
    let changed = write_if_changed(&desktop_path, entry.as_bytes())?;
    Ok(InstallReport {
        icons,
        desktop: if changed { Some(desktop_path) } else { None },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_assets_cover_every_advertised_size() {
        for size in ICON_SIZES {
            let bytes = png_for(size).unwrap_or_else(|| panic!("no PNG for {size}"));
            // PNG magic, then the IHDR width/height big-endian at offset 16.
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "size {size}");
            let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
            let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
            assert_eq!(
                (w, h),
                (size, size),
                "embedded PNG {size} has wrong dimensions"
            );
        }
        assert!(ICON_SVG.starts_with(b"<?xml"), "SVG must be XML");
        assert!(
            std::str::from_utf8(ICON_SVG).unwrap().contains("#1A1A2E"),
            "palette must match the Haven sibling icon"
        );
    }

    #[test]
    fn agent_variant_covers_every_size_and_changes_only_the_state_colours() {
        for size in ICON_SIZES {
            let bytes = agent_png_for(size).unwrap_or_else(|| panic!("no agent PNG for {size}"));
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "size {size}");
            let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
            let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
            assert_eq!((w, h), (size, size));
            // The two states must be different images, not the same bytes.
            assert_ne!(bytes, png_for(size).unwrap(), "size {size} is identical");
        }
        let idle = std::str::from_utf8(ICON_SVG).unwrap();
        let active = std::str::from_utf8(AGENT_ICON_SVG).unwrap();
        assert!(idle.contains("#1A1A2E"), "idle plate is Haven navy");
        assert!(!idle.contains("#F85149"), "idle eyes are not red");
        assert!(active.contains("#0969DA"), "active plate is blue");
        assert!(active.contains("#F85149"), "active eyes glow red");
        assert!(
            !active.contains("#1A1A2E"),
            "no navy left in the active state"
        );
        // Geometry is shared: the same shapes, only fills differ.
        let shapes = |s: &str| {
            s.lines()
                .filter(|l| {
                    l.trim_start().starts_with("<rect") || l.trim_start().starts_with("<path")
                })
                .map(|l| l.split("fill=").next().unwrap().trim().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(shapes(idle), shapes(active), "geometry must not change");
    }

    #[test]
    fn desktop_entry_has_the_required_fields() {
        let entry = desktop_entry(Path::new("/usr/bin/mutiny"));
        for line in [
            "Type=Application",
            "Name=Mutiny",
            "Icon=dev.mutiny.Terminal",
            "Exec=/usr/bin/mutiny",
            "Terminal=false",
            "Categories=System;TerminalEmulator;",
            "StartupWMClass=dev.mutiny.Terminal",
        ] {
            assert!(entry.contains(line), "missing {line:?} in:\n{entry}");
        }
        assert!(entry.starts_with("[Desktop Entry]\n"));
    }

    #[test]
    fn install_writes_a_complete_idempotent_tree() {
        let dir = std::env::temp_dir().join(format!("mutiny-icon-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let written = write_icons(&dir).expect("write icons");
        assert_eq!(
            written.len(),
            ICON_SIZES.len() * 2 + 2,
            "7 rasters and an SVG for each of the two states"
        );
        for size in ICON_SIZES {
            assert!(dir.join(hicolor_png_rel(size)).is_file(), "size {size}");
        }
        assert!(dir.join(hicolor_svg_rel()).is_file());

        // Second pass changes nothing, so icon caches are not invalidated.
        assert!(write_icons(&dir).expect("second pass").is_empty());

        let entry = dir.join(desktop_rel());
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        std::fs::write(&entry, desktop_entry(Path::new("/usr/bin/mutiny"))).unwrap();
        assert!(entry.is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hicolor_paths_use_the_app_id_consistently() {
        for size in ICON_SIZES {
            let rel = hicolor_png_rel(size);
            assert!(rel.ends_with(format!("{APP_ID}.png")));
            assert!(rel.to_string_lossy().contains(&format!("{size}x{size}")));
        }
        assert!(hicolor_svg_rel().ends_with(format!("{APP_ID}.svg")));
        assert!(desktop_rel().ends_with(format!("{APP_ID}.desktop")));
    }

    #[test]
    fn resolve_install_exec_prefers_outer_appimage_path() {
        let from_appimage = resolve_install_exec(Some(std::ffi::OsStr::new(
            "/home/user/Applications/Mutiny.AppImage",
        )))
        .expect("appimage exec");
        assert_eq!(
            from_appimage,
            PathBuf::from("/home/user/Applications/Mutiny.AppImage")
        );

        let fallback = resolve_install_exec(Some(std::ffi::OsStr::new(""))).expect("current_exe");
        assert!(fallback.is_absolute());
    }

    #[test]
    fn icns_ico_and_macos_plist_containers_are_well_formed() {
        let icns = build_icns_bytes();
        assert_eq!(&icns[..4], b"icns");
        let total = u32::from_be_bytes([icns[4], icns[5], icns[6], icns[7]]) as usize;
        assert_eq!(total, icns.len());
        assert_eq!(&icns[8..12], b"ic07");

        let ico = build_ico_bytes();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 5, 0]);
        let first_offset = u32::from_le_bytes([ico[18], ico[19], ico[20], ico[21]]) as usize;
        assert_eq!(first_offset, 6 + 5 * 16);
        assert_eq!(&ico[first_offset..first_offset + 8], b"\x89PNG\r\n\x1a\n");

        let plist = macos_info_plist("1.0.0");
        assert!(plist.contains("<string>dev.mutiny.Terminal</string>"));
        assert!(plist.contains("<string>Mutiny.icns</string>"));
    }
}
