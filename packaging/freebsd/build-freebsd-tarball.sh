#!/usr/bin/env bash
# Build a FreeBSD release tarball (x86_64 or aarch64) containing `mutiny`,
# LICENSE, NOTICE, and XDG desktop/hicolor assets.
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
  amd64|x86_64) ARCH="x86_64" ;;
  arm64|aarch64) ARCH="aarch64" ;;
esac

if [[ ! -x "$BIN" ]]; then
  echo "error: binary not found or not executable: $BIN" >&2
  exit 1
fi

NAME="mutiny-v${VERSION}-freebsd-${ARCH}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

STAGE="${WORK}/${NAME}"
mkdir -p "${STAGE}/share" "${OUT_DIR}"

install -m 0755 "$BIN" "${STAGE}/mutiny"
install -m 0644 "${ROOT}/LICENSE" "${STAGE}/LICENSE"
install -m 0644 "${ROOT}/NOTICE" "${STAGE}/NOTICE"
"${STAGE}/mutiny" install-desktop \
  --data-dir "${STAGE}/share" \
  --exec /usr/local/bin/mutiny >/dev/null

TARBALL="${OUT_DIR}/${NAME}.tar.gz"
tar -czf "$TARBALL" -C "$WORK" "$NAME"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$OUT_DIR" && sha256sum "${NAME}.tar.gz" > "${NAME}.tar.gz.sha256")
else
  (cd "$OUT_DIR" && sha256 -r "${NAME}.tar.gz" | awk '{print $1 "  " $2}' > "${NAME}.tar.gz.sha256")
fi
echo "built ${TARBALL}"
