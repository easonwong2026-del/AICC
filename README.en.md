# AICC · Magpie multi-provider quota companion

[简体中文](README.md)

AICC provides a macOS main console (UI V5), desktop widgets, and an Android e-ink quota panel covering every provider
and account in [Magpie](https://github.com/yetone/magpie), alongside WorkBuddy / Qoder account management, daily
check-ins, growth rewards, and scheduled WorkBuddy account rotation. AICC exposes a lightweight menu-bar status item
(Open Console / Settings / Quit), never launches a model proxy, and drops legacy standalone Codex / DeepSeek collectors.
Current release: **2.15.1 / macOS Build 30** ([Releases](https://github.com/easonwong2026-del/AICC/releases)).
The widget kind, its shared settings domain and existing instances are unchanged, so upgrading needs no re-adding.

## What it shows

Magpie reports three kinds of quota, and AICC renders all three without hard-coding providers or window names:

| Kind | Example | Rendering |
| --- | --- | --- |
| `subscription` | Codex `5 hours` / `7 days`, WorkBuddy `Credits`, Antigravity `Gemini · 7 days` | one line per window, original window name kept |
| `plan` | GLM Coding Plan, Command Code plans | as above, plus plan name and term |
| `balance` | API-key or account balance with splits | the amount itself, never converted to a percentage |

Window names are dynamic and may repeat — Antigravity returns `Gemini · 7 days` before a refresh and
`Gemini 3.8 Flash (High)` plus seven windows afterwards. Nothing in the model assumes five-hour or weekly windows.
Account identities are masked: the snapshot keeps a stable anonymous id and a first-character label, while emails,
raw account names, provider error text and credentials never reach disk.

Verified against real quota on this machine: **Codex, WorkBuddy, Antigravity only**. See the
[provider compatibility matrix](docs/PROVIDER-COMPATIBILITY.md) for per-provider status.

## macOS Widget

Small shows up to two quota cards, medium up to four; each card is one provider account with its first two windows,
`+N` when it has more, and a remainder badge when the widget cannot fit everything. Empty, offline, cached, failed
and unknown-provider states each render explicitly — a missing Codex account never disables the widget.
Clicking the widget asks the host for **one refresh across every provider**, then reloads the timeline.

Auto-refresh aims at five minutes per port in the Widget process; WidgetKit decides the real schedule, so this is a
reload cadence, not a live timer. Failures fall back to a per-port anonymized cache labelled as cached; readings
older than five minutes are marked cached, and snapshots older than 24 hours are not shown as quota.

Configuration (port, card count, optional provider filter) lives in the Widget's own display-settings domain and is
edited in the AICC settings window. The widget kind identifier and upgrade compatibility are unchanged; the static
configuration is kept because dynamic App Intents configuration cannot be registered reliably with this build path.

While any app window is in front, macOS dims desktop widgets into **accented rendering** — it tints all content white
and drops the background (*Dim widgets on desktop*, Automatically by default). AICC ships a separate palette for that
mode (translucent white surfaces, opaque text) so the numbers stay readable; to keep full colour all the time, set
System Settings → Desktop & Dock → Widgets → **Dim widgets on desktop** to *Never*.

A widget that is **solid black with no text at all** is a different failure: WidgetKit never loaded the extension.
With no data the tile still draws "未连接 Magpie", so an empty black tile means nothing ran. On the first launch
after an upgrade AICC clears the App's quarantine flag, re-registers the extension and restarts `chronod` by itself.
If it is still black, check in this order:

```bash
xattr -dr com.apple.quarantine /Applications/AICC.app   # a download marks the app, and extensions are judged alone
codesign --verify --deep --strict /Applications/AICC.app # must say "valid on disk"
```

`codesign` reporting `a sealed resource is missing or invalid` means something wrote inside the App bundle
(`Server/data` in 2.12.1); move it out and the seal — and the extension registration — come back immediately.

## Usage board widget (optional)

The widget gallery also offers **AICC Board** (the `large` family), a usage view that sits beside the quota widget
without touching it:

| Page | Shows |
| --- | --- |
| Overview | today's success ring, calls, errors, lowest remaining quota, today's tokens |
| Requests | latest model, status, latency, average TTFT, today's tokens, last three requests |
| Sessions | 30-day sessions, total tokens, estimated cost, top model |
| Context | cache-hit ratio and the input / output / cache-read / reasoning split |

- The four pages rotate every 15 seconds. A desktop widget cannot be swiped, so the timeline does the cycling;
  WidgetKit does not promise an exact clock, so it is approximate.
- Data comes straight from Magpie's local API (`/v1/magpie/quotas`, `/v1/magpie/usage`,
  `/v1/magpie/usage/requests?limit=3`), cached for 60 seconds, falling back to the last reading on failure.
- Dark mode reuses the reference project's AMOLED palette; light mode darkens the same hues; macOS 26's dimmed
  rendering falls back to white and opacity.
- Layout and palette follow [peterroe/magpie-usage-display](https://github.com/peterroe/magpie-usage-display) (MIT);
  see `THIRD_PARTY_NOTICES.md`.

## E-ink APK

The **1.2.8** APK (`versionCode 14`, signed with `CN=AICC Release`) reads the same generic snapshot through the paired, read-only HTTPS bridge and offers a switchable **Dual-Mode UI**:

- **Swiss Grid (default):** two low-quota focus cards plus a provider-diversified `2×2` grid (6 cards per page), clear bottom pagination controls, and bold borders + inverted badges for low/failed windows.
- **Desk Clock:** oversized tabular `HH:mm` clock, date/fleet status, inverted alert pill, and a `2×2` core-quota grid. Switchable via the header pill, footer button, or Settings.
- **Account Detail & Offline Signaling:** tap any card for a top-aligned, full-width window breakdown with `Prev / Next` account switching; offline state renders an inverted `OFFLINE` header pill and a dashed retry banner.
- **Settings:** bordered inputs, TLS 1.3 fingerprint display, layout/sort toggles, provider filter chips, and 1/2/all account counts. BOOX flash calibration, sleep pause, and wake refresh are preserved.

Devices declare `X-AICC-Schema: 3`; the bridge serves the old `codex` shape only when explicitly asked (`?format=2`).
Local control stays on loopback HTTP (`127.0.0.1:8765`), while LAN access listens on **HTTPS (`0.0.0.0:8767`, TLS 1.3 preferred)**
with **root certificate SPKI pinning** confirmed during pairing (see [BRIDGE_TLS](docs/BRIDGE_TLS.md)).
Bridge credentials are separate from Magpie's gateway key, stored in a `0600` file at
`~/Library/Application Support/AICC-Dashboard/bridge-token` (passed to `aicc-bridge` on stdin), and encrypted on Android with
Android Keystore (`usesCleartextTraffic="false"`, backup disabled). `AICC-Poke4S-1.2.8.apk` is published with [v2.14.1](https://github.com/easonwong2026-del/AICC/releases/tag/v2.14.1).

## Build and acceptance

The macOS bundle ships `aicc-bridge` and `aicc-account-worker` as separate executables in `Contents/Helpers`.
The bridge provides loopback HTTP, LAN HTTPS via rustls, and an anonymized Magpie cache. The account worker
owns SQLite, account credentials, and CA issuance. Python is used by build and CI tools.

```bash
cargo test --manifest-path bridge/Cargo.toml --locked
bash macos/build-aicc-swiftui.sh
bash scripts/smoke-test-bundled-server.sh dist/mac/AICC.app
```

See the [Chinese README](README.md) for the full command list, [migration notes](docs/MAGPIE-MIGRATION.md) for the API
contract, refresh policy and security boundary, and the [acceptance record](docs/ACCEPTANCE.md) for what was actually
run in this round. CI artifacts are candidates; they do not imply a release or an installation.
