#!/usr/bin/env bash
# Build portable Windows x86_64 .zip archive and Inno Setup per-user installer
# from an MSYS2 UCRT64 release build of `mutiny.exe`.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="${ROOT}/target/release/mutiny.exe"
OUT_DIR="${ROOT}/dist"
VERSION=""
MSYS_PREFIX="${MINGW_PREFIX:-/ucrt64}"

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

if [[ ! -f "$BIN" ]]; then
  echo "error: binary not found: $BIN" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

STAGE_NAME="mutiny-v${VERSION}-windows-x86_64"
STAGE="${WORK}/${STAGE_NAME}"
mkdir -p "${STAGE}/lib" "${STAGE}/share" "${OUT_DIR}"

cp -f "$BIN" "${STAGE}/mutiny.exe"
cp -f "${ROOT}/LICENSE" "${STAGE}/LICENSE"
cp -f "${ROOT}/NOTICE" "${STAGE}/NOTICE"

# Assemble Mutiny.ico and compile the windowless `mutinyw.exe` launcher with icon resource.
python3 - "${ROOT}" "${STAGE}/Mutiny.ico" "${WORK}/mutinyw.rc" <<'PY'
import pathlib, struct, sys

root = pathlib.Path(sys.argv[1])
ico_out = pathlib.Path(sys.argv[2])
rc_out = pathlib.Path(sys.argv[3])

frames = []
for dim, size in [(16, 16), (32, 32), (48, 48), (64, 64), (0, 256)]:
    p = root / f"assets/icon/hicolor/{size}x{size}/apps/dev.mutiny.Terminal.png"
    frames.append((dim, p.read_bytes()))

hdr = struct.pack("<HHH", 0, 1, len(frames))
offset = 6 + 16 * len(frames)
entries = []
for dim, data in frames:
    entries.append(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
    offset += len(data)

ico_out.write_bytes(hdr + b"".join(entries) + b"".join(d for _, d in frames))
rc_out.write_text(f'1 ICON "{ico_out.as_posix()}"\n')
PY

windres "${WORK}/mutinyw.rc" -O coff -o "${WORK}/mutinyw_res.o"
gcc -O2 -municode -mwindows \
  "${ROOT}/packaging/windows/mutinyw.c" \
  "${WORK}/mutinyw_res.o" \
  -o "${STAGE}/mutinyw.exe"

strip --strip-unneeded "${STAGE}/mutiny.exe" "${STAGE}/mutinyw.exe" 2>/dev/null || true

# Copy GTK4 / Pango / HarfBuzz / Cairo / Pixbuf DLL closure from /ucrt64/bin.
copy_pe_deps() {
  local target="$1"
  ldd "$target" 2>/dev/null | awk '/=>/ { print $3 }' | while read -r dll; do
    [[ -f "$dll" ]] || continue
    case "$dll" in
      "${MSYS_PREFIX}"/bin/*.dll|/ucrt64/bin/*.dll|/mingw64/bin/*.dll)
        local base
        base="$(basename "$dll")"
        if [[ ! -f "${STAGE}/${base}" ]]; then
          cp -Lf "$dll" "${STAGE}/${base}"
        fi
        ;;
    esac
  done
}

copy_pe_deps "${STAGE}/mutiny.exe"

for helper in gspawn-win64-helper.exe gspawn-win64-helper-console.exe gdbus.exe; do
  if [[ -f "${MSYS_PREFIX}/bin/${helper}" ]]; then
    cp -Lf "${MSYS_PREFIX}/bin/${helper}" "${STAGE}/${helper}"
    copy_pe_deps "${STAGE}/${helper}"
  fi
done

if [[ -d "${MSYS_PREFIX}/lib/gio/modules" ]]; then
  mkdir -p "${STAGE}/lib/gio/modules"
  for mod in "${MSYS_PREFIX}/lib/gio/modules"/*.dll; do
    [[ -f "$mod" ]] || continue
    cp -Lf "$mod" "${STAGE}/lib/gio/modules/"
    copy_pe_deps "$mod"
  done
fi

if [[ -d "${MSYS_PREFIX}/lib/gdk-pixbuf-2.0" ]]; then
  cp -a "${MSYS_PREFIX}/lib/gdk-pixbuf-2.0" "${STAGE}/lib/"
  find "${STAGE}/lib/gdk-pixbuf-2.0" -name '*.dll' -type f | while read -r pmod; do
    copy_pe_deps "$pmod"
  done
fi

# Transitive pass across copied DLLs in STAGE.
for dll in "${STAGE}"/*.dll; do
  [[ -f "$dll" ]] || continue
  copy_pe_deps "$dll"
done

if [[ -d "${MSYS_PREFIX}/share/glib-2.0/schemas" ]]; then
  mkdir -p "${STAGE}/share/glib-2.0/schemas"
  cp -f "${MSYS_PREFIX}/share/glib-2.0/schemas/gschemas.compiled" "${STAGE}/share/glib-2.0/schemas/" 2>/dev/null || {
    cp -f "${MSYS_PREFIX}/share/glib-2.0/schemas"/*.xml "${STAGE}/share/glib-2.0/schemas/" 2>/dev/null || true
    glib-compile-schemas "${STAGE}/share/glib-2.0/schemas"
  }
fi

"${STAGE}/mutiny.exe" install-desktop \
  --data-dir "${STAGE}/share" \
  --exec "${STAGE}/mutinyw.exe" >/dev/null

ZIP_NAME="${STAGE_NAME}.zip"
(cd "$WORK" && zip -qr "${OUT_DIR}/${ZIP_NAME}" "${STAGE_NAME}")
(cd "$OUT_DIR" && sha256sum "${ZIP_NAME}" > "${ZIP_NAME}.sha256")
echo "built ${OUT_DIR}/${ZIP_NAME}"

ISCC_BIN=""
for cand in \
  "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" \
  "/c/Program Files/Inno Setup 6/ISCC.exe" \
  "$(command -v ISCC.exe 2>/dev/null || true)"
do
  if [[ -n "$cand" && -x "$cand" ]]; then
    ISCC_BIN="$cand"
    break
  fi
done

if [[ -n "$ISCC_BIN" ]]; then
  WIN_STAGE="$(cygpath -w "$STAGE")"
  WIN_OUT="$(cygpath -w "$OUT_DIR")"
  WIN_ISS="$(cygpath -w "${ROOT}/packaging/windows/mutiny.iss")"
  "$ISCC_BIN" "/DMyAppVersion=${VERSION}" "/DStageDir=${WIN_STAGE}" "/DOutDir=${WIN_OUT}" "$WIN_ISS" >/dev/null
  SETUP_NAME="Mutiny-v${VERSION}-windows-x86_64-setup.exe"
  (cd "$OUT_DIR" && sha256sum "$SETUP_NAME" > "${SETUP_NAME}.sha256")
  echo "built ${OUT_DIR}/${SETUP_NAME}"
else
  echo "note: Inno Setup (ISCC.exe) not found; skipped .exe installer"
fi
