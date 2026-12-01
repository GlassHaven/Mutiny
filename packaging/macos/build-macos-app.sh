#!/usr/bin/env bash
# Build a relocatable macOS Mutiny.app bundle, compressed .dmg, and .tar.gz
# bundling GTK 4.22+, Pango/HarfBuzz/Cairo, GIO TLS modules, and GSettings
# schemas from Homebrew, with clean child-PTY environment scrubbing.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="${ROOT}/target/release/mutiny"
OUT_DIR="${ROOT}/dist"
VERSION=""
ARCH="$(uname -m)"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bin) BIN="$2"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --arch) ARCH="$2"; shift 2 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${ROOT}/Cargo.toml" | head -1)"
fi
VERSION="${VERSION#v}"

case "$ARCH" in
  arm64|aarch64) ARCH="aarch64" ;;
  x86_64|amd64) ARCH="x86_64" ;;
esac

if [[ ! -x "$BIN" ]]; then
  echo "error: binary not found or not executable: $BIN" >&2
  exit 1
fi

BREW_PREFIX="$(brew --prefix)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

STAGE="${WORK}/stage"
APP="${STAGE}/Mutiny.app"
CONTENTS="${APP}/Contents"
MACOS_DIR="${CONTENTS}/MacOS"
FW_DIR="${CONTENTS}/Frameworks"
RES_DIR="${CONTENTS}/Resources"

mkdir -p "$MACOS_DIR" "$FW_DIR" "${RES_DIR}/share" "$OUT_DIR"

# Stage binary as mutiny-bin and wrap with a launcher script that records host
# env markers for BundledEnvScrubber before pointing GTK/GIO at Contents/Resources.
install -m 0755 "$BIN" "${MACOS_DIR}/mutiny-bin"
"$BIN" install-desktop --data-dir "${RES_DIR}/share" --exec "${MACOS_DIR}/mutiny" >/dev/null

# Generate Mutiny.icns and Info.plist via python3 using the embedded PNGs.
python3 - "${ROOT}" "${RES_DIR}/Mutiny.icns" "${CONTENTS}/Info.plist" "${VERSION}" <<'PY'
import pathlib, struct, sys

root = pathlib.Path(sys.argv[1])
icns_out = pathlib.Path(sys.argv[2])
plist_out = pathlib.Path(sys.argv[3])
version = sys.argv[4]

chunks = []
for tag, size in [(b"ic07", 128), (b"ic08", 256), (b"ic09", 512)]:
    data = (root / f"assets/icon/hicolor/{size}x{size}/apps/dev.mutiny.Terminal.png").read_bytes()
    chunks.append(tag + struct.pack(">I", 8 + len(data)) + data)
body = b"".join(chunks)
icns_out.write_bytes(b"icns" + struct.pack(">I", 8 + len(body)) + body)

plist_out.write_text(f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>Mutiny</string>
  <key>CFBundleExecutable</key>
  <string>mutiny</string>
  <key>CFBundleIconFile</key>
  <string>Mutiny.icns</string>
  <key>CFBundleIdentifier</key>
  <string>dev.mutiny.Terminal</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Mutiny</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>{version}</string>
  <key>CFBundleVersion</key>
  <string>{version}</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
""")
PY

cat > "${MACOS_DIR}/mutiny" <<'EOF'
#!/bin/sh
set -eu
DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
CONTENTS="$(CDPATH= cd -- "${DIR}/.." && pwd)"
for var in DYLD_LIBRARY_PATH DYLD_FALLBACK_LIBRARY_PATH GDK_PIXBUF_MODULE_FILE GIO_EXTRA_MODULES GSETTINGS_SCHEMA_DIR XDG_DATA_DIRS; do
  eval "is_set=\${$var+x}"
  if [ "$is_set" = "x" ]; then
    eval "val=\$$var"
    export "MUTINY_HOST_SET_${var}=1"
    export "MUTINY_HOST_VAL_${var}=${val}"
  else
    export "MUTINY_HOST_UNSET_${var}=1"
  fi
done
export DYLD_FALLBACK_LIBRARY_PATH="${CONTENTS}/Frameworks:/usr/lib"
if [ -d "${CONTENTS}/Resources/share/glib-2.0/schemas" ]; then
  export GSETTINGS_SCHEMA_DIR="${CONTENTS}/Resources/share/glib-2.0/schemas"
fi
if [ -d "${CONTENTS}/Frameworks/gio-modules" ]; then
  export GIO_EXTRA_MODULES="${CONTENTS}/Frameworks/gio-modules"
fi
export XDG_DATA_DIRS="${CONTENTS}/Resources/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "${DIR}/mutiny-bin" "$@"
EOF
chmod 0755 "${MACOS_DIR}/mutiny"

# Recursively bundle non-system Homebrew dylibs and rewrite install names to
# @executable_path/../Frameworks/<dylib>.
python3 - "${MACOS_DIR}/mutiny-bin" "${FW_DIR}" "${BREW_PREFIX}" <<'PY'
import os, pathlib, shutil, subprocess, sys

main_bin = pathlib.Path(sys.argv[1])
fw_dir = pathlib.Path(sys.argv[2])
brew_prefix = sys.argv[3]

def otool_deps(path: pathlib.Path):
    out = subprocess.check_output(["otool", "-L", str(path)], text=True)
    deps = []
    for line in out.splitlines()[1:]:
        dep = line.strip().split(" (", 1)[0].strip()
        if dep:
            deps.append(dep)
    return deps

def is_system(dep: str) -> bool:
    return dep.startswith(("/System/", "/usr/lib/"))

queue = [main_bin]
seen = set()

while queue:
    target = queue.pop(0)
    if target in seen:
        continue
    seen.add(target)
    for dep in otool_deps(target):
        if is_system(dep) or dep.startswith("@executable_path/"):
            continue
        src = pathlib.Path(dep)
        if not src.exists() and dep.startswith("@rpath/"):
            cand = pathlib.Path(brew_prefix) / "lib" / dep.removeprefix("@rpath/")
            if cand.exists():
                src = cand
        if not src.exists():
            continue
        real_src = src.resolve()
        dest = fw_dir / src.name
        if not dest.exists():
            shutil.copy2(real_src, dest)
            os.chmod(dest, 0o755)
            subprocess.check_call([
                "install_name_tool", "-id",
                f"@executable_path/../Frameworks/{dest.name}",
                str(dest),
            ])
            queue.append(dest)
        subprocess.check_call([
            "install_name_tool", "-change",
            dep, f"@executable_path/../Frameworks/{dest.name}",
            str(target),
        ])
PY

if [[ -d "${BREW_PREFIX}/lib/gio/modules" ]]; then
  mkdir -p "${FW_DIR}/gio-modules"
  cp -Lf "${BREW_PREFIX}/lib/gio/modules"/*.so "${FW_DIR}/gio-modules/" 2>/dev/null || true
fi

if [[ -d "${BREW_PREFIX}/share/glib-2.0/schemas" ]]; then
  mkdir -p "${RES_DIR}/share/glib-2.0/schemas"
  cp -f "${BREW_PREFIX}/share/glib-2.0/schemas"/*.xml "${RES_DIR}/share/glib-2.0/schemas/" 2>/dev/null || true
  glib-compile-schemas "${RES_DIR}/share/glib-2.0/schemas" 2>/dev/null || true
fi

install -m 0644 "${ROOT}/LICENSE" "${RES_DIR}/LICENSE"
install -m 0644 "${ROOT}/NOTICE" "${RES_DIR}/NOTICE"

codesign --force --deep --sign - "$APP"

TAR_NAME="mutiny-v${VERSION}-macos-${ARCH}.tar.gz"
tar -czf "${OUT_DIR}/${TAR_NAME}" -C "$STAGE" Mutiny.app
(cd "$OUT_DIR" && shasum -a 256 "$TAR_NAME" > "${TAR_NAME}.sha256")

DMG_NAME="Mutiny-v${VERSION}-macos-${ARCH}.dmg"
ln -sf /Applications "${STAGE}/Applications"
hdiutil create -volname "Mutiny ${VERSION}" -srcfolder "$STAGE" -ov -format UDZO "${OUT_DIR}/${DMG_NAME}" >/dev/null
(cd "$OUT_DIR" && shasum -a 256 "$DMG_NAME" > "${DMG_NAME}.sha256")
echo "built ${OUT_DIR}/${DMG_NAME} and ${OUT_DIR}/${TAR_NAME}"
