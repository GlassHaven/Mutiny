<p align="center">
  <img src="assets/icon/hicolor/128x128/apps/dev.mutiny.Terminal.png" width="80" alt="Mutiny icon" />
</p>

<h1 align="center">Mutiny</h1>

<p align="center">
  Free, open-source Linux desktop terminal &amp; paired agent workspace:<br/>
  Pure Rust · GTK 4.22 · Wayland &amp; X11 · split, tab &amp; window pane mobility · tmux &amp; zellij constellation · paired <a href="https://github.com/GlassHaven/Haven">Haven</a> limb · consent-gated MCP endpoint
</p>

<p align="center">
  <a href="https://github.com/GlassHaven/Mutiny/releases/latest"><img src="https://img.shields.io/github/v/release/GlassHaven/Mutiny?style=flat-square&label=release&color=blue&sort=date" alt="Release" /></a>
  <a href="https://github.com/GlassHaven/Mutiny/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/GlassHaven/Mutiny/actions/workflows/ci.yml/badge.svg?branch=main" alt="Build" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-orange?style=flat-square" alt="License" /></a>
  <img src="https://img.shields.io/badge/Linux-GTK%204.22%2B-fcc624?style=flat-square&logo=linux&logoColor=black" alt="Linux GTK 4.22+" />
  <a href="https://github.com/GlassHaven/Mutiny/releases"><img src="https://img.shields.io/github/downloads/GlassHaven/Mutiny/total?style=flat-square&label=downloads&cacheSeconds=3600" alt="Downloads" /></a>
  <a href="https://ko-fi.com/glassontin"><img src="https://img.shields.io/badge/Ko--fi-support-ff5e5b?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi" /></a>
</p>

<p align="center">
  <a href="https://github.com/GlassHaven/Mutiny/releases/latest">GitHub Releases</a> &bull;
  <a href="https://github.com/GlassHaven/Haven">Haven for Android</a> &bull;
  <a href="https://glasshaven.github.io/Mutiny/translate.html">Translate</a>
</p>

---

## At a glance

- **[Terminal engine](docs/terminal-and-sessions.md#terminal-engine-and-rendering):** `alacritty_terminal` 0.26 rendered through GTK 4.22 `GtkSnapshot` nodes (NGL/Vulkan) with KWin server-side decorations, no libadwaita or C-ABI core, 10 000-line scrollback, chunked non-blocking search (`Ctrl+Shift+F`), IME + Pango fallback, Kitty inline images, and damage-driven per-cell layout caching.
- **[Bundled shell integration](docs/terminal-and-sessions.md#osc-escape-sequences):** zero-dotfile injection at spawn for `bash`, `zsh`, `fish`, and `nushell`, bringing `OSC 133` prompt jumping (`Ctrl+Shift+Up` / `Down`), command-output capture, exit codes, host-checked `OSC 7` working directories, `OSC 52` clipboard, and `OSC 777` desktop notifications.
- **[Pane, tab, and window mobility](docs/terminal-and-sessions.md#pane-tab-and-window-mobility):** terminal state and PTYs live outside GTK widgets, so panes move between splits, tabs, and windows without restarting shells; drag tabs to reorder, drag across windows to redock, drag out onto the desktop to tear off into a new window, or `Ctrl+Scroll` to scale terminal and tab fonts together.
- **[Multiplexer constellation](docs/terminal-and-sessions.md#multiplexer-constellation-tmux-and-zellij):** unified `Ctrl+Shift+S` session picker (`session-tree`) across local `tmux` and `zellij` constellations, SSH hosts, and paired Haven phone sessions, plus tiled grid windows (`open-session-grid`), layout/mux session restore, and a summonable scratch quick terminal (``Ctrl+Shift+` ``).
- **[Paired Haven 6.0 workspace](docs/haven-and-mcp.md#pairing-with-haven-60-and-remote-http-agents):** bidirectional desktop-to-phone peering over SSH forwards or any of Haven's 6 userspace tunnels (WireGuard, Tailscale, NetBird, Yggdrasil, OpenVPN, or AnyConnect, with no Android `VpnService` required), featuring tap-to-pair, source-CIDR filtering, live pairing lock, and `https://` CA pinning.
- **[Cross-device attention and handoff](docs/haven-and-mcp.md#cross-limb-haven-workflows):** unfocused desktop consent co-signing on Haven via HMAC-SHA256, inline GTK4 Auth Bar for stalled phone SSH prompts, live Haven OATH-TOTP injection (`Ctrl+Shift+Y`), focus-aware notification relay, one-chord session handoff (`Ctrl+Shift+H`), and media/URL/clipboard reach-back (`present-to-peer`).
- **[Agent transport (MCP and CLI)](docs/haven-and-mcp.md#one-binary-three-entry-points-two-unix-sockets):** one binary serving the GUI, `mutiny ctl`, and `mutiny mcp`, exposing 47 IPC verbs, 43 MCP tools, 32 GUI actions, and `ui://mutiny/*` resources held at parity by 263 automated tests.
- **[Consent ladder and redacted audit](docs/haven-and-mcp.md#consent-ladder-and-audit-trail):** carrier-assigned identity (`SO_PEERCRED` on Unix, SHA-256 token digests on HTTP) across Tiers 1 through 4 plus `PolicyChange`, Tier-3 rate-capped standing policies, an agent-active taskbar skull icon, and a durable byte-count-redacted audit log (`Ctrl+Shift+J`).
- **[Live-reload configuration](docs/configuration.md):** optional `$XDG_CONFIG_HOME/mutiny/config.toml` checked every 250 ms and an in-app Settings dialog (`Ctrl+Shift+,`) covering every config key.

See [docs/FEATURES.md](docs/FEATURES.md) for the feature index.

## Why one workspace

The pieces above matter because humans, multiplexers, agents, and a paired phone act on the same live panes rather than separate copies:

- Drag a running build split out onto the desktop (or onto a second Mutiny window on another monitor) -> the PTY, scrollback, and `OSC 133` command history move intact without restarting the shell.
- Step away from your workstation while an agent triggers a Tier-2 or Tier-4 consent prompt -> after 1.5 s unfocused, Mutiny relays the prompt over your Haven tunnel and verifies your phone approval with HMAC-SHA256.
- Start a `tmux` session on the desktop, press `Ctrl+Shift+H` -> Haven focuses or attaches that session on your phone; if an unfocused command runs past 20 s and finishes (`OSC 133;D`), Haven gets the exit-status alert with zero terminal output leaked.
- Hit a remote 2FA prompt in an SSH pane -> press `Ctrl+Shift+Y` to type the live OATH-TOTP code from Haven straight into the PTY without touching the clipboard; if a phone SSH session stalls on a key passphrase, answer it from Mutiny's inline GTK4 Auth Bar.
- Point any MCP-capable CLI or script at `mutiny mcp` -> it reads and drives the exact panes on screen through the same verb registry as the menu bar and command palette, while every call lands in `$XDG_STATE_HOME/mutiny/audit.jsonl`.

[Haven](https://github.com/GlassHaven/Haven) is the mobile workspace; Mutiny is its Linux desktop counterpart, owning Runtime and Presence on the workstation while delegating window decoration to KWin/GTK, multiplexing to `tmux` and `zellij`, and mesh/tunnel routing to SSH and Haven. Mutiny ships zero LLMs, zero chat panes, zero API keys, and zero telemetry, and runs standalone when unpaired. ([Vision](VISION.md).)

## Honest limits

- **No hidden multiplexer daemon:** plain-shell panes exit if Mutiny exits or crashes; session restore brings back windows, split ratios, cwds, and plain-text scrollback (without ANSI attributes) in fresh shells, while `tmux` and `zellij` panes re-attach to their surviving sessions.
- **Multiplexer passthrough:** bundled shell integration covers `bash`, `zsh`, `fish`, and `nushell` on direct shells; panes attached to `tmux` or `zellij` do not receive injected `OSC 133` markers, and `screen`/`abduco`/`dtach` are not discovered by the picker.
- **Protocol slices:** `OSC 8` hyperlinks and `OSC 9;4` progress are parsed in the engine without click/hover UI or a progress bar yet; Kitty graphics supports static PNG/RGB/RGBA without animation frames, file/shm transfers, or unicode placeholders; HTTP MCP is stateless `POST /mcp` without SSE streaming.
- **Session-scoped policies and Wayland focus:** Tier-3 standing policies live in memory for the current process run, and the quick-terminal shortcut (``Ctrl+Shift+` ``) fires while Mutiny has focus unless bound globally in your compositor.

## Languages

Available in 12 languages: English, Chinese (Simplified), Spanish, Hindi, Arabic (with RTL UI layout and an LTR terminal grid), Portuguese, Bengali, Russian, Japanese, Korean, French, and German. The interface follows `MUTINY_LANG` / `LC_ALL` / `LANG` by default or can be pinned in **Edit -> Settings**.

**Want to help translate?** Fix a phrasing or start a new language from the [web translation page](https://glasshaven.github.io/Mutiny/translate.html) with no local build setup; edits turn straight into a GitHub pull request. See [Languages and translation](docs/i18n.md) for details.

## Install

| Channel | Details |
| --- | --- |
| [GitHub Releases](https://github.com/GlassHaven/Mutiny/releases/latest) | `mutiny-v*-linux-x86_64.tar.gz` + `.sha256` (built on Arch Linux against GTK 4.22+) |
| Cargo (`git`) | `cargo install --git https://github.com/GlassHaven/Mutiny` |

After installing the binary, register the desktop launcher and `hicolor` icons under `~/.local/share`:

```sh
mutiny install-desktop
```

> Release tarballs link dynamically against Arch's GTK 4.22+ and `glibc`. On Ubuntu 26.04+, Fedora, or other distributions with GTK 4.22+, building from source via Cargo is the reliable path.

## Build from source

Requires [Rust](https://rustup.rs/) 1.92+ (edition 2024), `pkg-config`, `make`, a C linker, and **GTK 4.22 or newer** (Arch ships 4.24; Ubuntu 26.04 ships 4.22; Ubuntu 24.04 ships 4.14 and is too old):

```sh
pkg-config --modversion gtk4   # must be 4.22 or higher

# Arch Linux
sudo pacman -S --needed base-devel gtk4 rustup
rustup default stable

# Ubuntu 26.04+
sudo apt install build-essential pkg-config libgtk-4-dev

git clone https://github.com/GlassHaven/Mutiny.git
cd Mutiny
cargo build --release
./target/release/mutiny
```

Run the test and lint suite (263 tests run headlessly without a display; CI also runs them under Xvfb):

```sh
cargo test
./scripts/ci.sh
```

## Documentation

- [Features](docs/FEATURES.md): index of desktop, multiplexer, agent, and Haven capabilities.
- [Terminal, panes, and sessions](docs/terminal-and-sessions.md): VT engine, OSC sequences, Kitty inline images, mobility, `tmux`/`zellij` constellation, session restore, menus, and keybinds.
- [Haven peering, MCP, and consent](docs/haven-and-mcp.md): Unix sockets, `--http-bind` tap-to-pair, Haven 6.0 cross-limb consent/TOTP/handoff, 4-tier consent ladder, and Tier-3 standing policies.
- [Configuration and desktop integration](docs/configuration.md): every `config.toml` key, 250 ms live reload, Settings dialog, and `mutiny install-desktop`.
- [Languages and translation](docs/i18n.md): 12 locales, RTL handling, CI checks, and web translation workflow.
- [Benchmarks](benches/BASELINE.md): headless engine and Xvfb damage-tracking measurements (`cargo bench`).
- [Architecture notes](CLAUDE.md): contributor invariants (`Workspace` outside widgets, single 4 ms tick, stream-sliced OSC side channel).
- [Vision](VISION.md): product commitments, presence contract, and milestone diagnostic.

## Third-party libraries

| Library | Purpose | License |
| --- | --- | --- |
| [alacritty_terminal](https://github.com/alacritty/alacritty) | VT100/xterm terminal grid and PTY state machine | Apache-2.0 |
| [gtk4-rs](https://gtk-rs.org) / [GTK 4](https://www.gtk.org) | Pure-Rust bindings to GTK 4.22+, GSK NGL/Vulkan snapshot rendering, Pango, and GIO | MIT / LGPL-2.1+ |
| [clap](https://github.com/clap-rs/clap) | CLI parser for `mutiny`, `mutiny ctl`, and `mutiny mcp` | MIT / Apache-2.0 |
| [serde](https://serde.rs) / [serde_json](https://github.com/serde-rs/json) | Typed IPC, MCP JSON-RPC 2.0, session bundles, and locale catalogs | MIT / Apache-2.0 |
| [toml](https://github.com/toml-rs/toml) | `$XDG_CONFIG_HOME/mutiny/config.toml` parser and serializer | MIT / Apache-2.0 |
| [base64](https://github.com/marshallpierce/rust-base64) | `OSC 52` clipboard, Kitty graphics payloads, and HMAC signatures | MIT / Apache-2.0 |
| [libc](https://github.com/rust-lang/libc) | `SO_PEERCRED` peer verification, non-blocking pipe IO, and bounded PTY teardown | MIT / Apache-2.0 |

## Why AGPL & backing

A terminal paired over tunnels and driven through an MCP endpoint is reached over a network, where plain GPL distribution triggers do not fire. AGPL-3.0-or-later closes that gap on a shared human-and-agent surface: anyone running a modified Mutiny and letting users interact with it over a network must offer the source of that build, so a hosted fork cannot quietly strip the consent bar or the audit trail in private. Dependencies stay limited to crates.io and standard Linux system libraries so every line remains inspectable.

Mutiny builds on the crates and desktop libraries listed above, shaped by real desktop and Haven workflows, bug reports, and edge cases. Optional recurring support via [Ko-fi](https://ko-fi.com/glassontin) and [Liberapay](https://liberapay.com/GlassOnTin) helps cover hardware and power costs; development continues regardless of donations.

## License

[AGPL-3.0-or-later](LICENSE) &bull; [NOTICE](NOTICE)
