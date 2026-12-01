//! Windows resource script build step: embeds `Mutiny.ico` (assembled directly
//! from `assets/icon/hicolor/*/apps/dev.mutiny.Terminal.png`) into `mutiny.exe`
//! via `windres` when targeting Windows, with zero extra Cargo dependencies.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/hicolor/16x16/apps/dev.mutiny.Terminal.png");
    println!("cargo:rerun-if-changed=assets/icon/hicolor/32x32/apps/dev.mutiny.Terminal.png");
    println!("cargo:rerun-if-changed=assets/icon/hicolor/48x48/apps/dev.mutiny.Terminal.png");
    println!("cargo:rerun-if-changed=assets/icon/hicolor/64x64/apps/dev.mutiny.Terminal.png");
    println!("cargo:rerun-if-changed=assets/icon/hicolor/256x256/apps/dev.mutiny.Terminal.png");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let mut frames: Vec<(u8, Vec<u8>)> = Vec::new();
    for (dim, size) in [(16u8, 16u32), (32, 32), (48, 48), (64, 64), (0, 256)] {
        let p = manifest_dir
            .join("assets")
            .join("icon")
            .join("hicolor")
            .join(format!("{size}x{size}"))
            .join("apps")
            .join("dev.mutiny.Terminal.png");
        let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
        frames.push((dim, bytes));
    }

    let header_len = 6 + frames.len() * 16;
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    let mut offset = header_len as u32;
    for (dim, data) in &frames {
        let sz = data.len() as u32;
        ico.push(*dim);
        ico.push(*dim);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&sz.to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += sz;
    }
    for (_, data) in &frames {
        ico.extend_from_slice(data);
    }

    let ico_path = out_dir.join("mutiny.ico");
    let rc_path = out_dir.join("mutiny.rc");
    let obj_path = out_dir.join("mutiny_icon_res.o");
    std::fs::write(&ico_path, ico).expect("write mutiny.ico");
    std::fs::write(&rc_path, "1 ICON \"mutiny.ico\"\n").expect("write mutiny.rc");

    let windres = env::var("WINDRES").unwrap_or_else(|_| String::from("windres"));
    let status = Command::new(&windres)
        .current_dir(&out_dir)
        .args([
            "mutiny.rc",
            "-O",
            "coff",
            "-o",
            obj_path.to_str().expect("utf8 OUT_DIR"),
        ])
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", obj_path.display());
        }
        Ok(s) => eprintln!("cargo:warning=windres exited with {s}; skipping exe icon embed"),
        Err(e) => eprintln!("cargo:warning=windres not found ({e}); skipping exe icon embed"),
    }
}
