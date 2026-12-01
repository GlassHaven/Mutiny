# Terminal, panes, and sessions

## Terminal engine and rendering

Mutiny wraps `alacritty_terminal` 0.26 inside an off-widget `PaneEngine` and renders through GTK 4.22's `GtkSnapshot` render-node pipeline (NGL/Vulkan), without `GLArea` contexts, libadwaita, or a C-ABI terminal core. Server-side decorations (`xdg-decoration`) are left to KWin on KDE Plasma so Breeze titlebars behave natively.

- **Scrollback and chunked search:** 10 000 lines of scrollback by default (configurable up to 1 000 000). Viewport search (`Ctrl+Shift+F`) and `mutiny ctl search` share a chunked 512-line-per-tick cursor (~233 us worst case per 4 ms tick) so scanning full history never stalls input.
- **Bundled shell integration:** snippets for `bash`, `zsh`, `fish`, `nushell`, and PowerShell (`pwsh` / `powershell.exe`) are embedded in the binary and injected at spawn without modifying user dotfiles. Fresh panes get `OSC 133` prompt jumping (`Ctrl+Shift+Up` / `Down`), command-output capture, exit-code tracking, and host-checked local `OSC 7` working directories (normalizing RFC 8089 Windows drive URIs like `file://HOST/C:/...`).
- **Terminal queries and modern shells:** answers `XTVERSION`, `OSC 10`/`11` foreground/background queries, and `DCS` terminfo (`query-os-name` returns `linux`, `darwin`, `freebsd`, or `windows`; unsupported capabilities receive a clean `DCS 0 + r ST` decline), alongside `alacritty_terminal`'s own `DA1`, `DA2`, `DSR`, and Kitty keyboard replies. `fish` 4 starts without query timeouts.
- **Damage-driven per-cell rendering:** text is placed one glyph cluster per cell with a `(cluster, bold, italic)` Pango layout cache so fallback fonts never drift the cursor off the grid. Undamaged rows reuse cached render nodes; an idle frame under Xvfb rebuilds 1 row in ~4.9 us vs ~451.7 us for a full repaint.
- **Input, selection, mouse, and zoom:** `GtkIMMulticontext` IME input (CJK, dead keys, compose) with underlined preedit at the cursor and Pango/fontconfig fallback. Linux selection model: primary selection on drag, middle-click paste, separate `Ctrl+Shift+C` / `V` clipboard, sanitized bracketed paste. Programs enabling mouse mode (`tmux`, `vim`, `less`) receive SGR 1006 / X10 wheel and click events; hold `Shift` to override back to local scrollback/selection. Hold `Ctrl` + mouse wheel over the terminal or tab strip to scale both terminal font and session tab labels (`6` to `72` pt; `Ctrl+0` resets).
- **Exited-pane ring:** the last 8 exited panes retain their final screen and exit code so fast-failing startup commands stay inspectable over IPC and MCP.

### OSC escape sequences

| Sequence | Function | Notes |
| --- | --- | --- |
| `OSC 7` | Local working directory | Host-checked before updating pane cwd |
| `OSC 8` | Hyperlinks | Parsed in the VT grid; click/hover UI is not built yet |
| `OSC 9;4` | Progress state | Tracked on `PaneEngine`; chrome bar is not built yet |
| `OSC 10` / `11` | Foreground / background query | Reports active configured colors in 16-bit xterm RGB |
| `OSC 52` | Clipboard | Base64 clipboard integration |
| `OSC 133` | Semantic prompts (`A`/`B`/`C`/`D`) | Prompt jumping, command output capture, exit codes, unfocused long-command alerts |
| `OSC 777` | Desktop notification | `777;notify;<title>[;<body>]` -> `org.freedesktop.Notifications`, `!notify` tab badge, and unfocused Haven relay |

### Inline images (Kitty graphics slice)

Mutiny implements a vertical slice of the Kitty graphics protocol (`ESC _ G ... ST`): direct and chunked transmission, cell-anchored placement, deletion, and queries for PNG and raw RGB/RGBA payloads. Images scroll with the text they anchor to.

Humans and scripts can also place images directly:

```sh
mutiny ctl present-media /path/to/chart.png --cols 40 --rows 12
```

Agents call the `present_media` MCP tool (`Act` tier, consent-gated and audited), receiving `image_id` and `placement_id`. Animation frames, file/shared-memory transmission, unicode placeholders, and cursor-movement policies are not implemented.

## Pane, tab, and window mobility

Terminal state and PTYs live in an application-owned `Workspace` keyed by `PaneId`, outside GTK widgets. Widgets are disposable viewports rebuilt from the binary `SplitNode` tree.

- **Splits and divider ratios:** `split-right` (`Ctrl+Shift+R`) and `split-down` (`Ctrl+Shift+E`) build binary split trees. Dragged `GtkPaned` divider ratios clamp to `0.05..0.95` and persist across tab switches, pane moves, and session restore.
- **Live pane reparenting:** `detach-split` (`Ctrl+Shift+D`, titled *Move Pane to New Window*) pops a pane into its own top-level window and `move-pane` moves it into another tab without restarting its child shell or losing scrollback.
- **Wrapping tab strip and cross-window drag:** tabs sit in a height-capped scrolling `FlowBox` so opening dozens of tabs wraps within the window rather than stretching its minimum width. Drag a tab to reorder within a window, drag it onto another Mutiny window's tab strip or terminal area to redock across windows, or drag it out onto the desktop (or onto its own terminal viewport) to tear off into a new window.
- **Two-line labels:** tabs and picker rows show the session name on line 1 and the hostname (or SSH alias) on line 2. **View -> Toggle Tab Hostnames** hides the second line to halve tab height when vertical space is tight.
- **Attention routing:** `urgent-next` (`Ctrl+Shift+A`) jumps across windows, tabs, and splits to the next pane with a bell, `OSC 777` notification, failed/long unfocused command, or agent notice, or opens the `!haven` peer alerts inbox when unread phone alerts are waiting.

## Multiplexer constellation (`tmux` and `zellij`)

Mutiny composes with `tmux` and `zellij` rather than running its own background multiplexer daemon. On Windows, when `tmux` or `zellij` is not on the native `PATH` and `wsl.exe` is available, discovery and attach fall back to WSL automatically; if neither is installed, `New Session Tab` falls back to a plain PowerShell/shell tab.

- **Session picker (`Ctrl+Shift+S`, `mutiny ctl session-tree`):** lists local `tmux` and `zellij` sessions (nesting sibling sessions under `[sessions] root_session = "meta"` with active, busy `OSC 133;C`, and `!attention` rollups), configured SSH hosts (falling back to literal `~/.ssh/config` `Host` aliases via non-interactive `BatchMode=yes`), and paired Haven phone sessions and bridges. Press `Return` to open in a tab or `Shift+Return` in a new window; **Session -> Open Session Grid Window** tiles discovered sessions into one multi-pane window.
- **Shared attach, never takeover:** attaching runs `tmux new-session -A -s NAME` or `zellij attach --create NAME` without `-d`, so a session open on Haven stays connected on both screens. Set `[sessions] ignore_size = true` to pass `tmux -f ignore-size` when you do not want the desktop window resizing smaller viewers.
- **Closing a view vs ending a session:** closing a multiplexer-attached tab, pane, or window disconnects only this client (`Close Tab (session keeps running)`). Plain shells show plain `Close Tab` and exit the shell. **End Session** sits in its own menu section behind a confirmation defaulting to **Keep It Running** (Tier-4 `Irreversible` over IPC/MCP) and terminates the multiplexer session everywhere. Use `mutiny ctl sessions --unattached-only` to inspect detached sessions before pruning.
- **Tab context menu:** right-click an attached tab for *Hand Off Pane to Haven*, *Rename Session* (runs `tmux rename-session` or `zellij action rename-session` and updates every attached Mutiny pane), *Copy Session Name*, *Move to New Window*, *Close Tab (session keeps running)*, and *End Session*.

## Session restore and quick terminal

- **Session restore (`$XDG_STATE_HOME/mutiny/session.json`):** saved atomically on clean exit or `mutiny ctl save-session`, and loaded on startup unless `--no-restore` is passed. Reproduces window/tab/split layout, divider ratios, working directories, and plain-text scrollback. Plain-shell panes start fresh shells in their saved directories (no hidden daemon); multiplexer-attached panes re-attach to their saved `(kind, host, name)` session.
- **Quick terminal (``Ctrl+Shift+` ``):** summons or dismisses one scratch plain-shell window. Closing it via the window manager hides the window while keeping its shell alive; explicit **Session -> Close Window** destroys it. Focused-app shortcut only (Wayland has no client-initiated global hotkey or keep-above protocol without compositor configuration).

## Menus and keyboard shortcuts

Every GUI action belongs to one of five non-overlapping menus, locked by `tests/menu_ia.rs`:

| Menu | Scope | Actions |
| --- | --- | --- |
| **Session** | Sessions, windows, and layout | New Session Tab, New Session, Open Session (live submenu), Open Session Grid Window \| New Window, Quick Terminal, Save Session Layout \| Close Tab, Close Window |
| **Edit** | Focused pane content and settings | Copy Selection, Paste Clipboard \| Search Scrollback, Jump to Previous/Next Prompt \| Settings |
| **Pane** | Split structure and focus | Split Right, Split Down, Move Pane to New Window \| Close Pane \| Focus Next/Previous Pane, Jump to Next Urgent Pane |
| **Haven** | Paired-device handoff, TOTP, pairing, alerts | Hand Off Pane to Haven, Present to Haven, Insert Haven TOTP Code \| Pair Haven Device, Clear Haven Alerts |
| **View** | Chrome and introspection | Toggle Menu Bar, Toggle Tab Hostnames, Command Palette, Agent Activity & Audit Log, Keybind Cheatsheet |

The compact toolbar (`+ → ↓ ↗ ⌘ ? ☰`) keeps a persistent `☰` button on the right edge so the menu bar can always be restored with the mouse or `Ctrl+Shift+M`.

| Action | Shortcut |
| --- | --- |
| New window / new tab / close pane | `Ctrl+Shift+N` / `Ctrl+Shift+T` / `Ctrl+Shift+W` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` (or `Ctrl+PageDown` / `Ctrl+PageUp`) |
| Jump to tab 1 through 8 / last tab | `Alt+1` through `Alt+8` / `Alt+9` |
| Split right / split down | `Ctrl+Shift+R` / `Ctrl+Shift+E` |
| Move pane to new window (`detach-split`) | `Ctrl+Shift+D` |
| Focus next / previous pane | `Ctrl+Shift+]` / `Ctrl+Shift+[` |
| Jump to next urgent pane or `!haven` alert | `Ctrl+Shift+A` |
| Jump to previous / next `OSC 133` prompt | `Ctrl+Shift+Up` / `Ctrl+Shift+Down` |
| Copy / paste | `Ctrl+Shift+C` / `Ctrl+Shift+V` |
| Scale terminal and tab font / reset zoom | `Ctrl+Scroll` / `Ctrl+0` |
| Insert Haven TOTP code | `Ctrl+Shift+Y` |
| Search scrollback | `Ctrl+Shift+F` |
| Toggle menu bar | `Ctrl+Shift+M` |
| Command palette | `Ctrl+Shift+P` |
| Session picker (`tmux`, `zellij`, SSH, Haven) | `Ctrl+Shift+S` |
| Hand off multiplexer session to Haven | `Ctrl+Shift+H` |
| Quick terminal (summon or dismiss) | ``Ctrl+Shift+` `` |
| Settings | `Ctrl+Shift+,` |
| Agent activity and audit log | `Ctrl+Shift+J` |
| Keybind cheatsheet | `Ctrl+Shift+?` |

On macOS, `Cmd` aliases are registered alongside the `Ctrl+Shift` defaults (`Cmd+N`, `Cmd+T`, `Cmd+W`, `Cmd+C`, `Cmd+V`, `Cmd+F`, `Cmd+,`, `Cmd+D` / `Cmd+Shift+D`, `Cmd+Shift+P`, `Cmd+Shift+S`, `Cmd+1` through `Cmd+9`, `Cmd+Scroll`, and `Cmd+0`).

---

[← Features](FEATURES.md)
