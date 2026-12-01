#!/usr/bin/env bash
# Build a portable Type-2 AppImage (x86_64 or aarch64) bundling GTK 4.22+,
# Pango/HarfBuzz/Cairo, GIO TLS modules, and the matching glibc dynamic loader
# so Mutiny starts on older LTS distributions (such as Ubuntu 24.04 / Debian 12)
# without requiring FUSE at build time.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="${ROOT}/target/release/mutiny"
OUT_DIR="${ROOT}/dist"
VERSION=""
ARCH="$(uname -m)"
RUNTIME_PATH="${APPIMAGE_RUNTIME_PATH:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bin) BIN="$2"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --arch) ARCH="$2"; shift 2 ;;
    --runtime) RUNTIME_PATH="$2"; shift 2 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${ROOT}/Cargo.toml" | head -1)"
fi
VERSION="${VERSION#v}"

case "$ARCH" in
  x86_64|amd64) ARCH="x86_64" ;;
  aarch64|arm64) ARCH="aarch64" ;;
  *) echo "unsupported AppImage arch: $ARCH" >&2; exit 2 ;;
esac

if [[ ! -x "$BIN" ]]; then
  echo "error: binary not found or not executable: $BIN" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

APPDIR="${WORK}/Mutiny.AppDir"
mkdir -p "${APPDIR}/usr/bin" "${APPDIR}/usr/lib" "${APPDIR}/usr/share" "${OUT_DIR}"

install -m 0755 "$BIN" "${APPDIR}/usr/bin/mutiny"
if command -v strip >/dev/null 2>&1; then
  strip --strip-unneeded "${APPDIR}/usr/bin/mutiny" 2>/dev/null || true
fi

"${APPDIR}/usr/bin/mutiny" install-desktop \
  --data-dir "${APPDIR}/usr/share" \
  --exec mutiny >/dev/null

install -m 0755 "${ROOT}/packaging/appimage/AppRun" "${APPDIR}/AppRun"
cp -f "${APPDIR}/usr/share/applications/dev.mutiny.Terminal.desktop" "${APPDIR}/dev.mutiny.Terminal.desktop"
cp -f "${APPDIR}/usr/share/icons/hicolor/256x256/apps/dev.mutiny.Terminal.png" "${APPDIR}/dev.mutiny.Terminal.png"
ln -sf dev.mutiny.Terminal.png "${APPDIR}/.DirIcon"

# Leave host GPU/DRI dispatchers to the host system so hardware Vulkan/GL works
# across Mesa and proprietary drivers.
should_skip_lib() {
  local base="$1"
  case "$base" in
    linux-vdso.so*|ld-linux*.so*) return 0 ;;
    libGL.so*|libGLX.so*|libOpenGL.so*|libEGL.so*|libGLESv*.so*|libGLdispatch.so*) return 0 ;;
    libvulkan.so*|libdrm*.so*|libgbm.so*) return 0 ;;
    *) return 1 ;;
  esac
}

copy_elf_deps() {
  local target="$1"
  ldd "$target" 2>/dev/null | awk '
    /=> \// { print $3 }
    /^\t\// { print $1 }
  ' | while read -r lib; do
    [[ -f "$lib" ]] || continue
    local base
    base="$(basename "$lib")"
    if should_skip_lib "$base"; then
      continue
    fi
    if [[ ! -e "${APPDIR}/usr/lib/${base}" ]]; then
      cp -Lf "$lib" "${APPDIR}/usr/lib/${base}"
      chmod 0755 "${APPDIR}/usr/lib/${base}"
    fi
  done
}

copy_elf_deps "${APPDIR}/usr/bin/mutiny"

# Bundle GIO TLS modules (glib-networking) so `https://` Haven endpoints work.
for mod_dir in \
  /usr/lib/x86_64-linux-gnu/gio/modules \
  /usr/lib/aarch64-linux-gnu/gio/modules \
  /usr/lib64/gio/modules \
  /usr/lib/gio/modules
do
  if [[ -d "$mod_dir" ]]; then
    mkdir -p "${APPDIR}/usr/lib/gio/modules"
    for mod in "${mod_dir}"/*.so; do
      [[ -f "$mod" ]] || continue
      cp -Lf "$mod" "${APPDIR}/usr/lib/gio/modules/"
      copy_elf_deps "$mod"
    done
    break
  fi
done

# Second pass over bundled libs to ensure transitive dependencies (such as
# GnuTLS / Pango / Pixbuf deps pulled by GIO modules) are present.
for bundled in "${APPDIR}/usr/lib"/*.so*; do
  [[ -f "$bundled" ]] || continue
  copy_elf_deps "$bundled"
done

# Copy the matching dynamic linker so bundled glibc + libgtk-4 run cleanly on
# older glibc hosts (e.g. Ubuntu 24.04) without touching host LD_LIBRARY_PATH.
INTERP="$(readelf -l "${APPDIR}/usr/bin/mutiny" | sed -n 's/.*Requesting program interpreter: \(.*\)]/\1/p' | head -1)"
if [[ -z "$INTERP" || ! -f "$INTERP" ]]; then
  echo "error: could not locate ELF interpreter for ${BIN}: ${INTERP}" >&2
  exit 1
fi
cp -Lf "$INTERP" "${APPDIR}/usr/lib/ld-linux.so"
chmod 0755 "${APPDIR}/usr/lib/ld-linux.so"

# Bundle compiled GSettings schemas for GTK4 file/settings dialogs.
if [[ -d /usr/share/glib-2.0/schemas ]]; then
  mkdir -p "${APPDIR}/usr/share/glib-2.0/schemas"
  if [[ -f /usr/share/glib-2.0/schemas/gschemas.compiled ]]; then
    cp -f /usr/share/glib-2.0/schemas/gschemas.compiled "${APPDIR}/usr/share/glib-2.0/schemas/"
  elif command -v glib-compile-schemas >/dev/null 2>&1; then
    cp -f /usr/share/glib-2.0/schemas/*.xml "${APPDIR}/usr/share/glib-2.0/schemas/" 2>/dev/null || true
    glib-compile-schemas "${APPDIR}/usr/share/glib-2.0/schemas"
  fi
fi

mkdir -p "${APPDIR}/usr/share/licenses/mutiny"
install -m 0644 "${ROOT}/LICENSE" "${APPDIR}/usr/share/licenses/mutiny/LICENSE"
install -m 0644 "${ROOT}/NOTICE" "${APPDIR}/usr/share/licenses/mutiny/NOTICE"

if [[ -z "$RUNTIME_PATH" ]]; then
  CACHE_DIR="${XDG_CACHE_HOME:-${HOME}/.cache}/mutiny-packaging"
  mkdir -p "$CACHE_DIR"
  RUNTIME_PATH="${CACHE_DIR}/type2-runtime-${ARCH}"
  if [[ ! -s "$RUNTIME_PATH" ]]; then
    curl -fsSL \
      "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-${ARCH}" \
      -o "${RUNTIME_PATH}.tmp"
    chmod 0755 "${RUNTIME_PATH}.tmp"
    mv "${RUNTIME_PATH}.tmp" "$RUNTIME_PATH"
  fi
fi

SQUASHFS="${WORK}/appdir.squashfs"
mksquashfs "$APPDIR" "$SQUASHFS" \
  -root-owned \
  -noappend \
  -comp zstd \
  -Xcompression-level 15 \
  >/dev/null

APPIMAGE_NAME="Mutiny-v${VERSION}-linux-${ARCH}.AppImage"
APPIMAGE_PATH="${OUT_DIR}/${APPIMAGE_NAME}"
cat "$RUNTIME_PATH" "$SQUASHFS" > "$APPIMAGE_PATH"
chmod 0755 "$APPIMAGE_PATH"
(cd "$OUT_DIR" && sha256sum "$APPIMAGE_NAME" > "${APPIMAGE_NAME}.sha256")
echo "built ${APPIMAGE_PATH}"
