# Haven peering, MCP, and consent

## One binary, three entry points, two Unix sockets

Mutiny compiles GUI, CLI, and stdio MCP server into one binary:

```sh
mutiny                          # GTK4 GUI; binds operator and agent Unix sockets
mutiny install-desktop          # install icons + ~/.local/share/applications/dev.mutiny.Terminal.desktop
mutiny ctl list                 # operator CLI (47 IPC verbs, JSON output)
mutiny ctl save-session         # snapshot layout and attached sessions now
mutiny mcp --consent ask        # stdio JSON-RPC 2.0 MCP server (43 tools, 4 static + per-pane resources)
```

Two Unix domain sockets separate local operator trust from agent bridges:

- **Operator socket (`$XDG_RUNTIME_DIR/mutiny.sock`):** `mutiny ctl` connects here. Kernel `SO_PEERCRED` verifies same-uid ownership and assigns `ConsentMode::Operator`.
- **Agent socket (`$XDG_RUNTIME_DIR/mutiny-agent.sock`):** `mutiny mcp` connects here by default. Connections receive the mode pinned at GUI launch with `--agent-consent ask|paired|observe-only` (default `ask`). A bridge's `--consent` flag is a local ceiling that can restrict further, never escalate.

Override the operator socket with `--socket` or `MUTINY_SOCKET`; the agent socket sits beside it. Launching a second `mutiny` GUI against a live operator socket opens a new window in the running instance and exits.

## Pairing with Haven 6.0 and remote HTTP agents

Nothing listens on the network unless `--http-bind <IP:PORT>` is passed. Wildcard binds (`0.0.0.0`, `[::]`) are refused so the listener sits only on loopback (for SSH local/remote forwards) or an explicit tunnel address across Haven's 6 userspace tunnels (WireGuard, Tailscale, NetBird, Yggdrasil, OpenVPN, or AnyConnect):

```sh
mutiny --http-bind 100.64.0.5:18740 --http-allow-ip 100.64.0.0/24 --agent-consent ask
```

Pick an unused port (Haven's own reverse tunnel uses `127.0.0.1:8730` by default). Source-IP filtering (`--http-allow-ip`, repeatable, or `[peer] http_allowed_ips` in `config.toml`) rejects unauthorized source addresses before reading HTTP headers.

### Symmetric tap-to-pair and static peer tokens

- **Tap-to-pair (`initialize`):** enabled by default on `--http-bind` (disable at launch with `--no-http-pair` or live via `[peer] allow_http_pairing = false` in Settings or the `!haven` popover). An unauthenticated `POST /mcp` carrying `method: "initialize"` raises a single in-window Pairing Bar (concurrent pairing attempts receive HTTP `429`), lets you choose the peer's `ConsentMode`, returns a fresh `mty_...` bearer token in `result._meta["sh.mutiny/pairingToken"]`, and stores only its SHA-256 hash in `$XDG_CONFIG_HOME/mutiny/peers.json` (`0600`). Non-`initialize` unauthenticated requests fail with `401` before reading the body.
- **Outbound Haven pairing and TLS CA pinning:** pair a Haven phone endpoint from **Haven -> Pair Haven Device** or the CLI. When Haven serves `https://` (over OpenVPN, AnyConnect, or *Always HTTPS*), point `[peer] haven_ca_cert` at the exported Haven CA PEM file so `HavenPeerClient` pins TLS verification to that certificate:

```sh
mutiny ctl pair-haven --label pixel --url http://127.0.0.1:8740/mcp --enroll-signer
mutiny ctl enroll-haven-signer --id-or-label pixel
mutiny ctl list-peers
mutiny ctl revoke-peer --id-or-label pixel
```

- **Static CLI tokens:** you can also pre-configure named HTTP peers at launch, each with its own relay socket, audit identity, session-grant bucket, and optional `:paired` / `:observe-only` / `:ask` ceiling:

```sh
mutiny --http-bind 10.1.0.4:18740 \
  --http-peer phone=9f2c...:paired \
  --http-peer tablet=8c02...:observe-only
```

- **Structural never-Operator guarantee:** the HTTP listener has no reference to the operator socket and `parse_peer_mode` cannot produce `Operator`. Every network peer resolves strictly to `CarrierRole::Peer`. Requests are stateless JSON-RPC `POST /mcp` calls (`2025-06-18`); SSE streaming, MCP session IDs, and `DELETE` are not implemented.

### Cross-limb Haven workflows

Once paired in both directions, desktop and phone share attention and session surfaces:

- **HMAC-SHA256 consent co-signing:** when Mutiny is unfocused past `[peer] unfocused_grace_ms` (default `1500` ms), parked consent prompts relay to a signer-enrolled Haven device. Approvals verify against `EgressGrantSigner` HMAC-SHA256 with a bounded replay cache; first human action (desktop bar or phone tap) wins, and `PolicyChange` / Tier-4 `Irreversible` prompts enforce strict one-shot approval even if `"session"` is tapped on the phone.
- **Inline stalled SSH Auth Bar and TOTP:** if a Haven SSH connection stalls on a password, passphrase, or keyboard-interactive prompt, Mutiny shows an inline GTK4 Auth Bar resolved strictly by physical widget interaction (zero IPC/CLI/MCP password verbs). `Ctrl+Shift+Y` (`insert-peer-totp`, restricted to local `Operator`/GUI) fetches a live OATH-TOTP code from Haven and writes it straight to the focused PTY without touching the clipboard.
- **Focus-aware notifications and `!haven` inbox:** `OSC 777` notifications, agent notices, and unfocused `OSC 133;D` commands running at least `[notifications] long_command_secs` (default `20` s, never leaking command output or scrollback) relay to Haven via `raise_notification` under a per-peer `TokenBucket` (`1.0`/s, burst `5`). Inbound Haven alerts appear on the `!haven:<label>` pill (`list-peer-alerts`, `clear-peer-alerts`), with zero unprompted `list_notifications` calls unless `[notifications] inbound_shade_allowlist` is configured.
- **Session handoff and media reach-back:** `Ctrl+Shift+H` (`handoff-to-peer`) focuses or attaches the active multiplexer session on Haven. `present-to-peer` pushes an image, HTML/SVG/PDF/URL, or clipboard text onto the paired phone screen:

```sh
mutiny ctl handoff-to-peer
mutiny ctl present-to-peer --path /abs/path/chart.png --caption "Latency"
```

## Consent ladder and audit trail

Consent tier is a property of the verb, never claimed by the caller. Any wire envelope carrying a `consent_mode` field is rejected before dispatch.

| Tier | Wire name | Behaviour | Examples |
| --- | --- | --- | --- |
| 1 | `observe` | Read-only queries and `ui://mutiny/*` resources; no prompt | `list`, `snapshot`, `screen-text`, `search`, `list-sessions` (local) |
| 2 | `act` | Workspace or PTY writes; prompts on `ask`, covered by session grants or Tier-3 policies | `send-input`, `spawn-tab`, `split`, `present-media`, `list-sessions --host <ssh>` |
| 3 | `standing-policy` | Scoped, rate-capped, expiring grant proposed by an agent and installed by the operator | `propose-policy` (Observe) -> operator `install-policy` |
| Policy | `policy-change` | Mutates trust boundaries; always per-action confirmation, never covered by grants/policies/paired carriers | `install-policy`, `revoke-policy`, `pair-haven`, `enroll-haven-signer`, `revoke-peer` |
| 4 | `irreversible` | Destroys unrecoverable state; always per-action confirmation, never standing | `end-session`, `quit` |

- **Kernel-bound session grants:** tapping *Allow Session* binds the grant to `PeerIdentity { uid, pid, start_time }` (from `SO_PEERCRED` plus `/proc/<pid>/stat`), or to the per-peer token fingerprint on HTTP. Spoofing a `client` label cannot inherit another process's grant, and restarting an MCP bridge requires fresh approval. (Under standard Unix semantics, same-uid local processes can still connect directly to `mutiny.sock` as `Operator`; the `uid` gate blocks cross-user access.)
- **Fail-closed prompts:** consent bars are mouse-only (not keyboard-focusable and unreachable via `run-action`), so injected keystrokes cannot approve their own prompt. When neither a GUI window nor a signer-enrolled Haven peer is reachable, `ask` fails closed.
- **Durable redacted audit (`$XDG_STATE_HOME/mutiny/audit.jsonl`):** records sequence number, timestamp, verb, tier, carrier, peer identity, and decision (`8` MiB rotation, `256`-entry live viewer via `Ctrl+Shift+J`). Input payloads log byte counts only, never terminal text.

### Tier-3 standing policies

An agent can propose a scoped policy (`propose_policy`), which sits inert in **Agent Activity & Audit Log** (`Ctrl+Shift+J`) until the operator installs it:

```sh
mutiny ctl propose-policy --description "open tabs" --verbs spawn-tab,split \
  --max-calls-per-minute 30 --expires-in-minutes 60
mutiny ctl list-policies
mutiny ctl install-policy 1
mutiny ctl revoke-policy 1
```

Empty verb scopes, unknown slugs, `PolicyChange` verbs, and Tier-4 `Irreversible` verbs are rejected. Policies bind to the proposing `PeerIdentity`, enforce a rolling 60-second rate ceiling (falling back to per-action prompts when exceeded), audit covered calls as `approved-policy`, and live in memory for the current Mutiny run.

---

[← Features](FEATURES.md)
