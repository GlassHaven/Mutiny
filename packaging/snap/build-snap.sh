#!/usr/bin/env bash
# Build an installable classic Snap package (`mutiny_<ver>_<amd64|arm64>.snap`)
# bundling GTK 4.22+, Pango/HarfBuzz/Cairo, GIO TLS modules, and the matching
# glibc loader on top of `base: core24` so `sudo snap install --classic
# --dangerous mutiny_*.snap` works across Ubuntu 22.04, 24.04, and 26.04.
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
  x86_64|amd64) SNAP_ARCH="amd64" ;;
  aarch64|arm64) SNAP_ARCH="arm64" ;;
  *) echo "unsupported snap arch: $ARCH" >&2; exit 2 ;;
esac

if [[ ! -x "$BIN" ]]; then
  echo "error: binary not found or not executable: $BIN" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

STAGE="${WORK}/snap-stage"
mkdir -p \
  "${STAGE}/bin" \
  "${STAGE}/usr/bin" \
  "${STAGE}/usr/lib" \
  "${STAGE}/usr/share" \
  "${STAGE}/meta/gui" \
  "${OUT_DIR}"

install -m 0755 "$BIN" "${STAGE}/usr/bin/mutiny"
if command -v strip >/dev/null 2>&1; then
  strip --strip-unneeded "${STAGE}/usr/bin/mutiny" 2>/dev/null || true
fi

"${STAGE}/usr/bin/mutiny" install-desktop \
  --data-dir "${STAGE}/usr/share" \
  --exec mutiny >/dev/null

cp -f "${STAGE}/usr/share/icons/hicolor/256x256/apps/dev.mutiny.Terminal.png" "${STAGE}/meta/gui/icon.png"
sed 's|^Icon=.*|Icon=${SNAP}/meta/gui/icon.png|' \
  "${STAGE}/usr/share/applications/dev.mutiny.Terminal.desktop" \
  > "${STAGE}/meta/gui/mutiny.desktop"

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
    if [[ ! -e "${STAGE}/usr/lib/${base}" ]]; then
      cp -Lf "$lib" "${STAGE}/usr/lib/${base}"
      chmod 0755 "${STAGE}/usr/lib/${base}"
    fi
  done
}

copy_elf_deps "${STAGE}/usr/bin/mutiny"

for mod_dir in \
  /usr/lib/x86_64-linux-gnu/gio/modules \
  /usr/lib/aarch64-linux-gnu/gio/modules \
  /usr/lib64/gio/modules \
  /usr/lib/gio/modules
do
  if [[ -d "$mod_dir" ]]; then
    mkdir -p "${STAGE}/usr/lib/gio/modules"
    for mod in "${mod_dir}"/*.so; do
      [[ -f "$mod" ]] || continue
      cp -Lf "$mod" "${STAGE}/usr/lib/gio/modules/"
      copy_elf_deps "$mod"
    done
    break
  fi
done

for bundled in "${STAGE}/usr/lib"/*.so*; do
  [[ -f "$bundled" ]] || continue
  copy_elf_deps "$bundled"
done

INTERP="$(readelf -l "${STAGE}/usr/bin/mutiny" | sed -n 's/.*Requesting program interpreter: \(.*\)]/\1/p' | head -1)"
cp -Lf "$INTERP" "${STAGE}/usr/lib/ld-linux.so"
chmod 0755 "${STAGE}/usr/lib/ld-linux.so"

if [[ -d /usr/share/glib-2.0/schemas ]]; then
  mkdir -p "${STAGE}/usr/share/glib-2.0/schemas"
  if [[ -f /usr/share/glib-2.0/schemas/gschemas.compiled ]]; then
    cp -f /usr/share/glib-2.0/schemas/gschemas.compiled "${STAGE}/usr/share/glib-2.0/schemas/"
  elif command -v glib-compile-schemas >/dev/null 2>&1; then
    cp -f /usr/share/glib-2.0/schemas/*.xml "${STAGE}/usr/share/glib-2.0/schemas/" 2>/dev/null || true
    glib-compile-schemas "${STAGE}/usr/share/glib-2.0/schemas"
  fi
fi

install -m 0644 "${ROOT}/LICENSE" "${STAGE}/LICENSE"
install -m 0644 "${ROOT}/NOTICE" "${STAGE}/NOTICE"

cat > "${STAGE}/bin/mutiny-wrapper" <<'EOF'
#!/bin/sh
set -eu

SNAP_ROOT="${SNAP:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}"

for var in \
  LD_LIBRARY_PATH \
  GDK_PIXBUF_MODULE_FILE \
  GDK_PIXBUF_MODULEDIR \
  GIO_EXTRA_MODULES \
  GSETTINGS_SCHEMA_DIR \
  GTK_PATH \
  GTK_EXE_PREFIX \
  GTK_DATA_PREFIX \
  XDG_DATA_DIRS \
  FONTCONFIG_FILE \
  FONTCONFIG_PATH
do
  eval "is_set=\${$var+x}"
  if [ "$is_set" = "x" ]; then
    eval "val=\$$var"
    export "MUTINY_HOST_SET_${var}=1"
    export "MUTINY_HOST_VAL_${var}=${val}"
  else
    export "MUTINY_HOST_UNSET_${var}=1"
  fi
done

# Scrub Snap-injected variables inside spawned child PTY shells so launching
# other snaps (e.g. firefox, code) inside Mutiny never inherits SNAP_NAME=mutiny.
for var in \
  SNAP SNAP_NAME SNAP_INSTANCE_NAME SNAP_INSTANCE_KEY SNAP_REVISION \
  SNAP_VERSION SNAP_ARCH SNAP_DATA SNAP_COMMON SNAP_USER_DATA \
  SNAP_USER_COMMON SNAP_LIBRARY_PATH SNAP_COOKIE SNAP_CONTEXT SNAP_REAL_HOME
do
  unset "MUTINY_HOST_SET_${var}" "MUTINY_HOST_VAL_${var}"
  export "MUTINY_HOST_UNSET_${var}=1"
done

if [ -d "${SNAP_ROOT}/usr/share/glib-2.0/schemas" ]; then
  export GSETTINGS_SCHEMA_DIR="${SNAP_ROOT}/usr/share/glib-2.0/schemas"
fi
if [ -d "${SNAP_ROOT}/usr/lib/gio/modules" ]; then
  export GIO_EXTRA_MODULES="${SNAP_ROOT}/usr/lib/gio/modules"
fi
export XDG_DATA_DIRS="${SNAP_ROOT}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"

HOST_LIBS="/usr/lib/x86_64-linux-gnu:/lib/x86_64-linux-gnu:/usr/lib/aarch64-linux-gnu:/lib/aarch64-linux-gnu:/usr/lib64:/lib64:/usr/lib:/lib"
if [ -n "${LD_LIBRARY_PATH:-}" ]; then
  LIB_PATH="${SNAP_ROOT}/usr/lib:${LD_LIBRARY_PATH}:${HOST_LIBS}"
else
  LIB_PATH="${SNAP_ROOT}/usr/lib:${HOST_LIBS}"
fi

exec "${SNAP_ROOT}/usr/lib/ld-linux.so" --library-path "${LIB_PATH}" "${SNAP_ROOT}/usr/bin/mutiny" "$@"
EOF
chmod 0755 "${STAGE}/bin/mutiny-wrapper"

cat > "${STAGE}/meta/snap.yaml" <<EOF
name: mutiny
title: Mutiny
version: '${VERSION}'
summary: Pure Rust and GTK4 desktop terminal with pane mobility and consent-gated MCP
description: |
  Mutiny is a Linux desktop terminal built in pure Rust and gtk4-rs (GTK 4.22+)
  for Wayland and X11. Panes move between splits, tabs, and windows without
  restarting shells, and humans and agents share one consent-gated verb surface
  locally (mutiny ctl, mutiny mcp) or paired with Haven over encrypted tunnels.
license: AGPL-3.0-or-later
architectures:
  - ${SNAP_ARCH}
base: core24
confinement: classic
grade: stable
apps:
  mutiny:
    command: bin/mutiny-wrapper
EOF

SNAP_NAME="mutiny_${VERSION}_${SNAP_ARCH}.snap"
SNAP_PATH="${OUT_DIR}/${SNAP_NAME}"

if command -v snap >/dev/null 2>&1; then
  snap pack --check-skeleton "$STAGE"
  snap pack --filename="$SNAP_NAME" "$STAGE" "$OUT_DIR" >/dev/null
else
  mksquashfs "$STAGE" "$SNAP_PATH" \
    -noappend \
    -comp xz \
    -no-xattrs \
    -no-fragments \
    -all-root \
    >/dev/null
fi

(cd "$OUT_DIR" && sha256sum "$SNAP_NAME" > "${SNAP_NAME}.sha256")
echo "built ${SNAP_PATH}"
