#!/usr/bin/env bash
# Guard against hardcoded user-facing prose in Mutiny's GTK4 UI and menu code
# that bypasses crate::i18n::tr(). Mirrors Haven's scripts/check-i18n-hardcoded.sh.
#
# Flagged patterns in src/ui/ and src/action.rs (outside #[cfg(test)] blocks):
#   1. GTK widget constructors with literal prose:
#        Label::new(Some("Prose…"))
#        Button::with_label("Prose…")
#        CheckButton::with_label("Prose…")
#   2. Dialog titles, placeholders, tooltips, and markup headings:
#        .title("Prose…") / .set_title(Some("Prose…"))
#        .set_placeholder_text(Some("Prose…"))
#        .set_tooltip_text(Some("Prose…"))
#        .set_markup("<b>Prose…</b>")
#   3. Settings dialog helper calls:
#        heading("Prose…") / entry("Prose…", …) / spin("Prose…", …) / check("Prose…", …)
#   4. Menu labels:
#        MenuItem::new(Some("Prose…") / append_submenu(Some("Prose…")
#
# Excluded:
#   - Non-prose technical tokens / symbols ("Mutiny", "tmux", "zellij", "none",
#     "↑", "↓", "✕", "● haven", "unfocused", "always", "off").
#   - Code after `#[cfg(test)]`.
set -euo pipefail
cd "$(dirname "$0")/.."

python3 - <<'PY'
import re
import sys
from pathlib import Path

REPO = Path.cwd()
FILES = [
    REPO / "src" / "action.rs",
    REPO / "src" / "ui" / "window.rs",
    REPO / "src" / "ui" / "terminal_view.rs",
]

# Intentional brand names / protocol tokens / symbols that should not be translated.
ALLOW_EXACT = {
    "Mutiny",
    "tmux",
    "zellij",
    "none",
    "unfocused",
    "always",
    "off",
    "↑",
    "↓",
    "✕",
    "● haven",
    "haven",
    "#",
}

PATTERNS = [
    ("Label::new", re.compile(r'Label::new\(\s*Some\(\s*"([^"]+)"')),
    ("Button::with_label", re.compile(r'Button::with_label\(\s*"([^"]+)"')),
    ("CheckButton::with_label", re.compile(r'CheckButton::with_label\(\s*"([^"]+)"')),
    (".title()", re.compile(r'\.title\(\s*"([^"]+)"')),
    (".set_title()", re.compile(r'\.set_title\(\s*Some\(\s*"([^"]+)"')),
    ("set_placeholder_text", re.compile(r'set_placeholder_text\(\s*Some\(\s*"([^"]+)"')),
    ("set_tooltip_text", re.compile(r'set_tooltip_text\(\s*Some\(\s*"([^"]+)"')),
    ("set_markup", re.compile(r'set_markup\(\s*"<b>([^<{]+)</b>"')),
    ("MenuItem::new", re.compile(r'MenuItem::new\(\s*Some\(\s*"([^"]+)"')),
    ("append_submenu", re.compile(r'append_submenu\(\s*Some\(\s*"([^"]+)"')),
    ("settings heading/row", re.compile(r'\b(?:heading|entry|spin|check)\(\s*"([^"]+)"')),
]

hits = []
for path in FILES:
    if not path.exists():
        continue
    rel = path.relative_to(REPO)
    lines = path.read_text(encoding="utf-8").splitlines()
    for lineno, line in enumerate(lines, 1):
        if line.strip().startswith("#[cfg(test)]"):
            break
        stripped = line.strip()
        if stripped.startswith("//") or "i18n-ignore" in stripped:
            continue
        for kind, pat in PATTERNS:
            for m in pat.finditer(line):
                val = m.group(1)
                if val in ALLOW_EXACT:
                    continue
                if val.startswith("http://") or val.startswith("https://"):
                    continue
                if not any(ch.isalpha() for ch in val):
                    continue
                hits.append((rel, lineno, kind, val))

if hits:
    print("✖ Hardcoded user-facing GTK UI strings found (move to locales/en.json + i18n::tr()):")
    for rel, lineno, kind, val in hits:
        print(f"  {rel}:{lineno} [{kind}]: {val!r}")
    sys.exit(1)

print("✓ No hardcoded user-facing GTK UI strings in src/ui/ or src/action.rs.")
PY
