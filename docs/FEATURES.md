# Features

Mutiny is a Linux desktop terminal in pure Rust and `gtk4-rs` (`v4_22`), built for KDE Plasma and GTK desktops on Wayland and X11. Humans and agents share one pane workspace, one verb vocabulary, and one consent-gated audit trail, standalone or paired with [Haven](https://github.com/GlassHaven/Haven) on Android.

Each area has its own reference page below; the [README](../README.md) has a short summary.

- **[Terminal, panes, and sessions](terminal-and-sessions.md):** `alacritty_terminal` 0.26 VT engine, bundled bash/zsh/fish/nushell integration, OSC 7/8/9;4/52/133/777 sequences, Kitty inline images, split/tab/window pane mobility with drag-to-redock and tear-off, `tmux` and `zellij` constellation picker, session restore, quick terminal, and the menu and keybind reference.
- **[Haven peering, MCP, and consent](haven-and-mcp.md):** pairing with Haven 6.0 over SSH forwards or Haven's 6 userspace tunnels, authenticated HTTP MCP listener (`peers.json`, SHA-256 token hashes, source-CIDR filtering, TLS CA pinning), HMAC-SHA256 cross-limb consent co-signing, inline stalled SSH Auth Bar, TOTP injection, focus-aware notification relay, session handoff, and the 4-tier consent ladder with Tier-3 standing policies.
- **[Configuration and desktop integration](configuration.md):** `$XDG_CONFIG_HOME/mutiny/config.toml` reference with defaults and clamping rules, 250 ms live reload, the in-app Settings dialog (`Ctrl+Shift+,`), and `mutiny install-desktop` with the agent-active taskbar icon.
- **[Languages and translation](i18n.md):** 12 supported locales (including RTL Arabic UI with an LTR terminal grid), locale selection, CI coverage checks, and contributing via the [web translation page](https://glasshaven.github.io/Mutiny/translate.html).

---

[README](../README.md) · [Vision](../VISION.md) · [Translate](translate.html) · [Benchmarks](../benches/BASELINE.md)
