#!/usr/bin/env bash
# The same checks CI runs, locally. Tests are forced displayless so this
# reproduces the headless job rather than accidentally using your desktop.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== i18n hardcoded UI string check =="
./scripts/check-i18n-hardcoded.sh

echo "== i18n locale coverage & placeholder check =="
python3 scripts/check-i18n-coverage.py

echo "== i18n translation export staleness check =="
python3 scripts/i18n_export.py
if [ -f docs/i18n/strings.json ] && git ls-files --error-unmatch docs/i18n/strings.json >/dev/null 2>&1; then
  git diff --exit-code -- docs/i18n/strings.json
fi

echo "== cargo fmt --check =="
cargo fmt --check

echo "== cargo clippy --all-targets -- -D warnings =="
cargo clippy --all-targets -- -D warnings

echo "== cargo test (no display) =="
# Empty, not unset: unsetting WAYLAND_DISPLAY makes GTK fall back to the
# default wayland-0 socket and connect to the user's session anyway. CI sets
# these empty, so match it exactly.
WAYLAND_DISPLAY= DISPLAY= GDK_BACKEND=x11 cargo test

echo "== cargo bench --no-run =="
cargo bench --no-run

echo "all checks passed"
