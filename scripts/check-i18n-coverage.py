#!/usr/bin/env python3
"""Fail when a key in locales/en.json is missing from any shipped locale, when
placeholder tokens ({name}) drift, when a locale carries stale/extra keys, or
when Rust source references a missing key (or leaves an unused key behind).

Mirrors Haven's scripts/check-i18n-coverage.py for Mutiny's 12 shipped locales.
Pure stdlib Python; runs in <1s in scripts/ci.sh and GitHub Actions CI.
"""
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LOCALES_DIR = REPO / "locales"
LOCALES = ["ar", "bn", "de", "es", "fr", "hi", "ja", "ko", "pt", "ru", "zh"]
PLACEHOLDER_RE = re.compile(r"\{([A-Za-z0-9_]+)\}")
TR_CALL_RE = re.compile(r'\bi18n::tr(?:_fmt)?\(\s*"([a-z0-9_]+)"')
ACTION_SLUG_RE = re.compile(r'slug:\s*"([a-z0-9-]+)"')


def placeholders(text: str) -> set[str]:
    return set(PLACEHOLDER_RE.findall(text))


def load_catalog(path: Path) -> dict[str, str]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"{path} must be a JSON object")
    for k, v in data.items():
        if not isinstance(k, str) or not isinstance(v, str):
            raise ValueError(f"{path}: key/value for {k!r} must be strings")
    return data


def main() -> int:
    en_path = LOCALES_DIR / "en.json"
    if not en_path.exists():
        print(f"✖ Missing source catalog: {en_path}", file=sys.stderr)
        return 1

    en = load_catalog(en_path)
    errors = 0

    for loc in LOCALES:
        path = LOCALES_DIR / f"{loc}.json"
        if not path.exists():
            print(f"✖ Missing locale catalog: locales/{loc}.json", file=sys.stderr)
            errors += 1
            continue
        cat = load_catalog(path)
        missing = sorted(set(en) - set(cat))
        extra = sorted(set(cat) - set(en))
        if missing:
            errors += len(missing)
            print(
                f"✖ locales/{loc}.json: {len(missing)} missing — {', '.join(missing)}",
                file=sys.stderr,
            )
        if extra:
            errors += len(extra)
            print(
                f"✖ locales/{loc}.json: {len(extra)} unknown extra keys — {', '.join(extra)}",
                file=sys.stderr,
            )
        for key, en_val in sorted(en.items()):
            if key not in cat:
                continue
            loc_val = cat[key]
            if not loc_val.strip():
                errors += 1
                print(
                    f"✖ locales/{loc}.json: empty translation for '{key}'",
                    file=sys.stderr,
                )
                continue
            en_ph = placeholders(en_val)
            loc_ph = placeholders(loc_val)
            if en_ph != loc_ph:
                errors += 1
                print(
                    f"✖ locales/{loc}.json: placeholder mismatch on '{key}' "
                    f"(en={sorted(en_ph)}, {loc}={sorted(loc_ph)})",
                    file=sys.stderr,
                )

    # Verify every key referenced in src/**/*.rs exists in locales/en.json.
    used_keys: set[str] = set()
    for rs in sorted((REPO / "src").rglob("*.rs")):
        text = rs.read_text(encoding="utf-8")
        for m in TR_CALL_RE.finditer(text):
            key = m.group(1)
            used_keys.add(key)
            if key not in en:
                errors += 1
                rel = rs.relative_to(REPO)
                print(
                    f"✖ {rel}: references unknown i18n key '{key}'",
                    file=sys.stderr,
                )

    # ActionSpec titles/summaries are looked up dynamically by slug in action.rs.
    action_rs = (REPO / "src" / "action.rs").read_text(encoding="utf-8")
    for m in ACTION_SLUG_RE.finditer(action_rs):
        slug_key = m.group(1).replace("-", "_")
        for suffix in ("title", "summary"):
            k = f"action_{slug_key}_{suffix}"
            used_keys.add(k)
            if k not in en:
                errors += 1
                print(
                    f"✖ src/action.rs: missing i18n key '{k}' for action slug '{m.group(1)}'",
                    file=sys.stderr,
                )

    unused = sorted(set(en) - used_keys)
    if unused:
        errors += len(unused)
        print(
            f"✖ locales/en.json: {len(unused)} unused keys — {', '.join(unused)}",
            file=sys.stderr,
        )

    if errors:
        print(
            f"\n{errors} i18n coverage/key error(s). Update locales/*.json, then rerun "
            f"scripts/i18n_export.py and commit docs/i18n/strings.json.",
            file=sys.stderr,
        )
        return 1

    print(
        f"✓ All {len(en)} English keys exist with matching placeholders across all "
        f"{len(LOCALES)} locales and match src/ usage."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
