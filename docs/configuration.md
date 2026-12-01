# Configuration and desktop integration

## Configuration file (`config.toml`)

Mutiny reads `$XDG_CONFIG_HOME/mutiny/config.toml` (falling back to `~/.config/mutiny/config.toml` on Unix, or `%USERPROFILE%\.config\mutiny\config.toml` on Windows). Paired peer records live beside it in `peers.json` (mode `0600` on Unix; owner-only SDDL DACL `D:P(A;;FA;;;<UserSID>)` on Windows). The config file is optional: a fresh install runs on built-in defaults without writing a file until you save from **Edit -> Settings** (`Ctrl+Shift+,`).

Precedence is **CLI flag -> `config.toml` -> built-in default**. Launch overrides (`--font`, `--font-size`, `--cols`, `--rows`) are re-applied on every reload so editing `config.toml` does not discard launch flags.

Every supported key and its built-in default:

```toml
[ui]
language = "auto"              # "auto" (follow MUTINY_LANG/LC_ALL/LANG) or en/ar/bn/de/es/fr/hi/ja/ko/pt/ru/zh

[font]
family = "Monospace"
size = 11                      # points, clamped 6..72

[colors]
background = "#16181d"
foreground = "#e6e9ef"
cursor = "#89b4fa"
selection = "#3b5278"
accent = "#5c9ef5"             # active-pane top bar
palette = [                    # 16 ANSI entries (0..15)
  "#1e222a", "#e06c75", "#98c379", "#e5c07b",
  "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
  "#5c6370", "#f38ba8", "#a6e3a1", "#f9e2af",
  "#89b4fa", "#cba6f7", "#94e2d5", "#ffffff",
]

[geometry]
initial_cols = 100             # new pane grid width, clamped 20..500
initial_rows = 30              # new pane grid height, clamped 5..200
window_width = 980             # new windows, clamped 320..7680
window_height = 640            # new windows, clamped 200..4320
padding_px = 6.0               # viewport padding, clamped 0..64
tab_strip_max_height_px = 96   # clamped 32..600; tab strip scrolls past this height

[terminal]
scrollback_lines = 10000       # capped at 1000000 (applies to newly spawned panes)

[sessions]
hosts = []                     # SSH hosts to scan; empty falls back to literal ~/.ssh/config Host aliases
tmux_program = "tmux"
zellij_program = "zellij"
ssh_program = "ssh"
# tmux_socket = "/tmp/private.sock"   # optional tmux -S socket
connect_timeout_s = 5          # clamped 1..60
discovery_timeout_ms = 8000    # clamped 200..60000
remote_term = "xterm-256color" # TERM used when attaching over SSH
create_if_missing = true       # attach-or-create semantics
ignore_size = false            # true passes tmux -f ignore-size
show_exited = true             # include zellij EXITED sessions, badged
refresh_interval_s = 15        # background submenu/picker refresh interval; 0 disables
preferred = "tmux"             # New Session Tab target: "tmux", "zellij", or "none"
root_session = "meta"          # constellation root session nesting sibling sessions; "" disables

[peer]
relay_unfocused_consent = true # relay parked consent prompts to a signer-enrolled Haven device when unfocused
unfocused_grace_ms = 1500      # clamped 0..60000; unfocused delay before relaying consent
# default_haven_ssh_profile = "workstation"   # optional Haven SSH profile ID for handoff/present
allow_http_pairing = true      # false rejects unauthenticated HTTP initialize pairing with 401
http_allowed_ips = []          # source IPs or CIDRs allowed on --http-bind; empty allows any address reaching the bind
# haven_ca_cert = "/path/to/haven-mcp-ca.pem" # optional Haven CA PEM for https:// endpoints (OpenVPN, AnyConnect, Always HTTPS)

[notifications]
long_command_secs = 20         # unfocused OSC 133;D alert threshold in seconds; 0 disables
peer_relay_mode = "unfocused"  # "unfocused", "always", or "off" for Haven raise_notification mirroring
inbound_shade_allowlist = []   # empty = Haven-own events only; package substrings opt into list_notifications
```

### Live reload and error handling

- **250 ms stat check:** `config.toml` is checked every 250 ms. Font, colors, ANSI 16 palette, padding, peer settings, and notification thresholds apply immediately to open windows; `geometry` window dimensions and `scrollback_lines` apply to newly created windows and panes.
- **Survivable errors:** unknown keys fail parsing (`deny_unknown_fields`) so typos surface with a warning while keeping the previous active config in place. Invalid `#rrggbb` colors fall back per key, a non-16-entry palette falls back to the default palette, out-of-range numbers clamp, and deleting `config.toml` restores defaults.
- **In-app Settings (`Ctrl+Shift+,`):** exposes an editable control for every config key above, verified in CI by `tests/settings_dialog.rs`.

## Desktop launcher and agent-active icon

Mutiny embeds its idle and agent-active SVG/PNG icon sets (`16` through `512` px) inside the binary and stages them into `$XDG_CACHE_HOME/mutiny/icons` at startup, so running from a source checkout displays the window icon without system installation.

To install a permanent desktop launcher and `hicolor` icons under `~/.local/share` (or `~/Applications/Mutiny.app` on macOS):

```sh
mutiny install-desktop
```

`install-desktop` writes `~/.local/share/applications/dev.mutiny.Terminal.desktop` pointing `Exec` at the binary you ran it from (or at `$APPIMAGE` when invoked from an AppImage), comparing contents first so unchanged files do not churn desktop icon caches. Packagers can pass `--data-dir <dir>` and `--exec <cmd>` to stage desktop assets inside `.deb`, `.rpm`, `.snap`, or tarball roots. On Windows, the Inno Setup installer registers Start Menu and optional Desktop shortcuts pointing at the windowless `mutinyw.exe` launcher while placing `mutiny.exe` on the user's `PATH` for `mutiny ctl` and `mutiny mcp`.

While a non-Operator agent carrier has acted within the last 15 seconds, the window and taskbar icon switch from the idle navy skull (`dev.mutiny.Terminal`) to a blue plate with red-glowing terminal-cell eyes (`dev.mutiny.Terminal.Agent`), driven by the exact signal as the in-window agent activity pill so taskbar and window chrome always agree.

---

[← Features](FEATURES.md)
