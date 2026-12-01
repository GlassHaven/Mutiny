#!/usr/bin/env bash
# Build a Debian/Ubuntu .deb package (amd64 or arm64) targeting systems with
# GTK 4.22+ (Ubuntu 26.04+, Debian testing/sid).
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
  x86_64|amd64) DEB_ARCH="amd64" ;;
  aarch64|arm64) DEB_ARCH="arm64" ;;
  *) echo "unsupported deb arch: $ARCH" >&2; exit 2 ;;
esac

if [[ ! -x "$BIN" ]]; then
  echo "error: binary not found or not executable: $BIN" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

STAGE="${WORK}/pkg"
mkdir -p \
  "${STAGE}/DEBIAN" \
  "${STAGE}/usr/bin" \
  "${STAGE}/usr/share/doc/mutiny" \
  "${OUT_DIR}"

install -m 0755 "$BIN" "${STAGE}/usr/bin/mutiny"
if command -v strip >/dev/null 2>&1; then
  strip --strip-unneeded "${STAGE}/usr/bin/mutiny" 2>/dev/null || true
fi

"${STAGE}/usr/bin/mutiny" install-desktop \
  --data-dir "${STAGE}/usr/share" \
  --exec /usr/bin/mutiny >/dev/null

install -m 0644 "${ROOT}/NOTICE" "${STAGE}/usr/share/doc/mutiny/copyright"
install -m 0644 "${ROOT}/LICENSE" "${STAGE}/usr/share/doc/mutiny/LICENSE"

INSTALLED_KB="$(du -sk "${STAGE}/usr" | awk '{print $1}')"

cat > "${STAGE}/DEBIAN/control" <<EOF
Package: mutiny
Version: ${VERSION}
Section: x11
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: libgtk-4-1 (>= 4.22), libc6 (>= 2.38), libglib2.0-0t64 | libglib2.0-0, libpango-1.0-0, libcairo2
Recommends: tmux | zellij, openssh-client
Maintainer: GlassHaven <https://github.com/GlassHaven/Mutiny>
Homepage: https://github.com/GlassHaven/Mutiny
Description: Pure Rust and GTK4 desktop terminal with pane mobility and MCP
 Mutiny is a Wayland and X11 desktop terminal built in pure Rust and gtk4-rs.
 Panes move across splits, tabs, and windows without restarting shells, and
 humans and agents share one consent-gated verb surface locally or paired with
 Haven over encrypted tunnels.
EOF

DEB_NAME="mutiny_${VERSION}_${DEB_ARCH}.deb"
DEB_PATH="${OUT_DIR}/${DEB_NAME}"
dpkg-deb --build --root-owner-group "$STAGE" "$DEB_PATH" >/dev/null
(cd "$OUT_DIR" && sha256sum "$DEB_NAME" > "${DEB_NAME}.sha256")
echo "built ${DEB_PATH}"
