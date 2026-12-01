#!/usr/bin/env bash
# Build a Fedora/RHEL/openSUSE .rpm package from a compiled mutiny binary.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="${ROOT}/target/release/mutiny"
OUT_DIR="${ROOT}/dist"
VERSION=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bin) BIN="$2"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${ROOT}/Cargo.toml" | head -1)"
fi
VERSION="${VERSION#v}"
# RPM Version forbids hyphens (e.g. 1.0.0-rc1 -> 1.0.0~rc1)
RPM_VERSION="${VERSION//-/\~}"

BIN="$(realpath "$BIN")"
if [[ ! -x "$BIN" ]]; then
  echo "error: binary not found or not executable: $BIN" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "${WORK}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS} "${OUT_DIR}"

rpmbuild -bb "${ROOT}/packaging/rpm/mutiny.spec" \
  --define "_topdir ${WORK}" \
  --define "_mutiny_version ${RPM_VERSION}" \
  --define "_mutiny_bin ${BIN}" \
  --define "_mutiny_root ${ROOT}"

find "${WORK}/RPMS" -name '*.rpm' -type f | while read -r rpm; do
  base="$(basename "$rpm")"
  cp -f "$rpm" "${OUT_DIR}/${base}"
  (cd "$OUT_DIR" && sha256sum "$base" > "${base}.sha256")
  echo "built ${OUT_DIR}/${base}"
done
