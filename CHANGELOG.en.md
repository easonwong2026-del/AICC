# Changelog (English)

[简体中文完整记录](CHANGELOG.md)

This file summarizes the current and recent public releases. The Chinese changelog contains the older detailed history.

## 2.16.0 - 2026-12-02

### New "Prism" app icon (#136, closes #135)

- Replaced the placeholder icon with the blue Prism artwork kept at `macos/branding/AICC-Prism.png`; the build now derives all 10 `AppIcon.icns` slots (16–1024, Retina included) from that PNG, byte-identical across repeated builds, and fails loudly when `sips`/`iconutil` is missing instead of falling back to the old monochrome placeholder.
- 16/32 px and light/dark backgrounds were checked offscreen; Finder and Dock appearance is left for the install check.

### In-app DMG download with SHA-256 verification (#137)

- Settings → General → About & Updates: when the manifest carries `sha256`, "Download" now runs in-app with progress and cancellation, then streams a CryptoKit SHA-256 check; a mismatch deletes the file and points to the Release page, and only a verified DMG is revealed in Finder.
- HTTPS-only, trusted hosts (including GitHub CDN redirects), a 200 MB cap counted against received bytes, and decode-time validation of `sha256` as 64 hex digits.
- Quitting or cancelling cleans temporary files; duplicate clicks cannot start concurrent downloads.

### Release note

- Starting with this version the bundle no longer embeds a Python runtime; bridging runs entirely on the Rust `aicc-bridge`. The "bundled Python 3.14" line in the v2.15.1 notes describes the previous artifact only.

## 2.15.1 - 2026-11-27

### Console Disclosure Fix & Magpie 401 Fallback Clarity (#132)

- **Full-row clickable disclosure sections:** replaced all 6 macOS native `DisclosureGroup` sections (`授权详情`, `奖励`, `账号信息`, `配置详情`) with `ConsoleDisclosureSection` so clicking anywhere on the header row toggles smoothly with hover feedback and a rotating chevron.
- **Direct own-authorization shortcut:** accounts that only have a Magpie borrowed authorization now surface an "添加自有授权" button directly inside `授权详情` and on the inline travel-failure notice.
- **Smarter stale-Magpie 401 handling:** when Buddy Travel gets HTTP 401 and `resync_magpie_access` reads back the exact same token, `account-worker` immediately falls back to a usable `own` authorization if present, or reports a clear localized explanation instead of raw HTML 401 output.

## 2.15.0 - 2026-11-26

### In-App Update Checker & Experience (#131)

- **Hardened update engine:** forward-compatible `UpdateInfo` decoding (with optional `sha256` and `releaseSummary`), pre-network `currentVersion` validation, SemVer + same-version `build` comparison, `minimumSystemVersion` macOS compatibility checks, streaming byte-cap via `URLSession.bytes(for:)`, HTTPS + trusted GitHub/configured host enforcement on redirects and responses, `#if DEBUG` gating for `AICC_UPDATE_MANIFEST_URL`, strict SemVer 2.0.0 prerelease leading-zero rejection, and zero warnings under Swift 6 strict concurrency.
- **Settings, Console & Menu Bar integration:** Settings → General → About & Updates shows current version/build, a 24-hour silent auto-check toggle, last-checked timestamp, and one-click Download / Release Notes / Ignore Version actions; Menu Bar adds "Check for Updates…" plus a dynamic update banner and tooltip; Main Console sidebar displays a non-intrusive inline update notice.
- **Release & CI guardrails:** added `scripts/validate-update-manifest.sh` to CI, updated `scripts/release-publish.sh` to read `LSMinimumSystemVersion` from `Info.plist`, and expanded `UpdateServiceTests` to 21 unit tests.

### Stability, Leak Fixes & Hygiene (#127, #128, #129, #130)

- **WorkBuddy stale temporary-restore fix (#128):** settles temporary restore metadata on rotation recovery and guards against UID mismatches so locally authorized accounts are not mislabeled as temporary logins.
- **Full-stack resource, session, snapshot & TLS leak fixes (#129):** cleans up macOS pipe readability handlers, timeout timers, shutdown tasks, `URLSession` delegate retain cycles, and sheet timers/QR re-renders; bounds Rust auth session maps, shares `reqwest::Client`, adds RAII tick guards, and removes plaintext switch snapshots after settlement; moves Python LAN TLS handshake off the accept thread and fixes lock descriptor leaks.
- **Refactoring, cleanup & restored tests (#127, #130):** split Rust `handlers` module with zero compiler warnings, removed orphaned fixtures and dead code, bounded `widget-health.log`, and restored 36 previously skipped Swift unit tests in `Package.swift`.

## 2.14.1 - 2026-11-26

### Fixes & Console Polish (#124, #125)

- **Scheduled rotation idle probe (#124):** falls back from `ioreg -c IOHIDSystem -d 1` to `/usr/sbin/ioreg -l` on macOS 26/27 so nightly rotation no longer skips every tick as "idle unreadable".
- **Borrowed authorization expiry mirror (#124):** `sync_mirror` reads live `expires` from `plugin-auth.json` for Magpie-backed rows without copying tokens or changing broker priority.
- **10-minute foreground refresh & state consistency (#125):** unified `ConsoleAccountsRefreshCoordinator` and `ConsoleAccountsAutoRefreshScheduler`, separated `lastSuccessAt` / `lastAttemptAt` / `lastError`, added spin prevention and lazy worker failure lookup, and aligned authorization rows with fleet summary status.
- **Read-only cache & polish (#125):** added `MagpieLoginsCache` (`OnceCell`) in `account-worker`, sidebar attention badges, shortcuts (`⌘R`, `⌘,`, `⌘1–⌘4`), native hover feedback and Qoder banner dismissal.

### E-ink APK (1.2.8 / #126)

- **Dual-mode UI redesign:** switchable between Swiss Grid (two focus cards + `2×2` provider-diversified grid, 6 cards per page) and Desk Clock (oversized tabular clock + alert pill + `2×2` core cards).
- **Direct touch navigation & account detail page:** tap any card to open a top-aligned, full-width detail page with `Prev / Next` account switching and normalized credit labels; clear bottom pagination replaces single-direction blind tapping; explicit inverted `OFFLINE` pill and dashed retry banner.
- **Redesigned Settings & signed HTTPS APK:** bordered inputs, TLS 1.3 fingerprint banner, layout/sort/provider filters; shipped as `AICC-Poke4S-1.2.8.apk` (`versionCode 14`, `CN=AICC Release`) with LAN HTTPS + SPKI pinning verified on POKE4S.

## 2.14.0 - 2026-11-22

### UI V5 & Menu Bar (#115–#121)

- **UI V5 console redesign:** unified design system across Overview, AI Accounts, Quota Dashboard, Task Center, Settings Center (#118) and Automation Center (#119), with single refresh entry points and state-driven check-in actions (#120).
- **Menu bar status item (#121):** added Open Console / Settings / Quit actions so the `.accessory` app is always reachable and cleanly quittable.

### WorkBuddy nightly account rotation (#113)

- **Rotate several accounts on a schedule and return to the one you started with**:
  A at 22:30 → B, C, D in turn → **A** at 07:00 (not C). The first session is
  snapshotted separately, so restore never depends on "the previous stop".
- **Off by default.** Window, weekdays, accounts and dwell time are configurable;
  cross-midnight windows, one run per day, no catch-up after a missed start.
- **Two credential modes**: long-lived own grant (probed read-only before each hop;
  401 skips that account) and Magpie access-only (re-read every time, skipped when the
  remaining lifetime cannot cover the dwell plus restore margin).
- **Never overwrites you**: a manual switch during the night stops the plan; restore
  refuses to touch a login the plan did not create.
- **Evidence, not fabrication**: read-only activity checks before and after each hop,
  reported separately from "switch succeeded" and "credential accepted".
- The scheduler lives inside AICC's account worker: **it stops when AICC quits or the Mac
  sleeps**, and the UI says so.
- Database migrated to v29 (`workbuddy_rotation_plan` / `run` / `step`); 7 new RPCs plus a dry-run mode.

### Install & Widget Self-Heal (#123)

- **Confirmed support for both `/Applications` and `~/Applications`** (`docs/INSTALL_PATH_ROOT_CAUSE.md`), with `安装说明.txt` in the DMG explaining Gatekeeper approval.
- **Identity-based widget self-repair:** matches Bundle ID + main binary `cdhash` before clearing quarantine / re-registering `pluginkit`, retrying when a step fails.

## 2.13.0 - 2026-11-18

### Growth center · rewards

- **Streak rewards are visible and claimable.** The account detail page shows the 7 / 14 / 28-day tiers,
  lottery chances, makeup cards and the dates that can be made up (read-only `growth.rewards.status`).
- **Three write actions are wired, each behind a guard rail:** draw / redeem / makeup go through
  live balance preview -> explicit confirmation -> local ledger -> exactly one request -> server recheck.
  Unknown outcomes can only be rechecked, never re-sent; an unreadable ledger says "unknown", not zero.

### Growth center · activity

- **Four-account activity board** on the overview page: today's activity, today's check-in, streak length,
  days left to the next tier and active days in the last week. Two growth GETs per account, plus one
  read-only POST (check-in state) only when the local record cannot answer.
- **Check-in and activity are separate signals.** Check-in reports confirmed (local) / confirmed (server) /
  not checked in / failed / unconfirmed. Local success is judged only by the stored `claimed` / `already`
  values, and a confirmed local record sends no extra request.
- **Seven diagnoses, each with its own action:** `active`, `checkin_only`, `checkin_unverified`, `inactive`,
  `stale_stats`, `unknown`, `needs_auth`. Unknown and delayed states never nag the user; auth problems ask
  for re-authorization.
- **No activity is ever faked.** No client emulation, no batch conversations, no one-click activity. When a
  real task is needed, AICC only points at the official client and rechecks afterwards.

### Reliability

- Activity coverage adds a 45-case diagnosis matrix, day rollover, offline, 401/network failures,
  per-account attribution, server-only streak values, no-write-on-refresh and a guard that debug probes
  stay out of release builds.
- The check-in state query only falls back on 404; 401/403/429/5xx/timeouts never retry, never refresh
  a token and never submit a check-in.

### CI

- Path filters plus concurrency cancellation bring a full PR run from about 15 minutes to about 7.

## 2.12.2 - 2026-10-27

### macOS

- **Desktop widgets rendered as a solid black tile.** The bridge wrote its runtime data into
  `Contents/Resources/Server/data/` inside the App bundle. An ad-hoc signature hashes every file, so two added
  files (`host_id`, `magpie_last_success.json`) made `codesign --verify --deep --strict` report
  `a sealed resource is missing or invalid`. With the seal broken macOS stops registering the Widget extension
  (it disappears from chronod's registry) and Desktop draws the system's empty shell: a black rectangle with no
  text on it.
- **Root cause.** With `EINK_DATA_DIR` unset, `collectors/magpie.py` fell back to `data/` beside the script —
  inside an installed App, the bundle itself. Any resolved directory inside a `.app` is now redirected to
  `~/Library/Application Support/AICC-Dashboard/data` with one line on stderr. A source checkout still uses
  `./data` and an explicit `EINK_DATA_DIR` still wins.
- **Self-healing after an upgrade.** The first launch of a new build recursively clears `com.apple.quarantine`
  from its own bundle, re-registers the extension with `pluginkit -a`, and restarts `chronod`. Each step logs a
  line with its exit status to `~/Library/Logs/AICC-Dashboard/widget-health.log`.
- **The App no longer hangs after an upgrade.** The bridge secret lived in a login-keychain item whose ACL is
  bound to the signing identity; an ad-hoc rebuild changes cdhash, so `SecItemCopyMatching` waits for an
  access-authorization dialog that an `LSUIElement` menu-bar App cannot show, parking the App in launch forever.
  The secret now lives in `~/Library/Application Support/AICC-Dashboard/bridge-token` (0600), and the old item is
  read at most once during migration under a two-second deadline.
- **Ship-time guard.** `validate-widget-bundle.sh` asserts no `Server/data` exists inside the bundle and that
  `codesign --verify --deep --strict` passes; `smoke-test-bundled-server.sh` starts the server inside a `.app`
  without `EINK_DATA_DIR` and asserts it does not write into the bundle.
- **Tests.** `DataRootTests` (five cases) added to `tests/test_magpie.py`; `WidgetInstallationTests` (six cases)
  cover the App Translocation path rules.

### Docs

- Both READMEs now separate "widget is blank after an upgrade" from "widget is solid black" and give the commands
  to check each.

## 2.12.1 - 2026-10-26

### E-ink APK

- **Fixed: paired device showing no data.** Discovery probes without a credential and marks the server pairing-required; the follow-up probe with the stored token fetched the snapshot but never cleared that mark, so the app dropped the data and asked to pair again. A DHCP lease change, a router reboot or one timed-out poll was enough. A successful probe now clears it.
- **Fixed: refresh wedged for good.** The in-flight flag was only cleared on the happy path, so an unexpected error blocked every later refresh until a restart. It clears in a `finally` now.
- **Fixed: "Magpie 暂无额度" right after start.** The bridge has nothing to answer with until its first Magpie read lands; a refresh in that window drew an empty panel and then waited a whole interval. An empty answer retries after 15 s, four times.
- New test `reProbeWithStoredCredentialClearsPairingFlag`; APK is `1.2.7-pencil-home` (versionCode 13).

### Build and docs

- `release-publish.sh` takes the repository and both manifest URLs from `remote.origin.url`, so a fork publishes to itself.
- Both READMEs now state the released version.

## 2.11.0 - 2026-10-21

### Quota model

- **No longer Codex-only**: the contract is `schema_version: 3`. Any provider and any window name Magpie reports is kept; subscription windows, plans and balances are all supported, and the `provider == "codex"` filter plus the fixed `five_hour` / `weekly` mapping are gone.
- **Semantics over guesses**: the vendor's own `display` wins, then a remaining percentage, otherwise unknown. Balances stay money, missing reset times are not invented. Credit windows report what is left (`4650 credits`, `共 4727`).
- **Account anonymity**: snapshots, caches and logs keep a stable anonymous id and a first-character label only.
- **Bridge**: read-only local Magpie API with `X-AICC-Schema` negotiation; the old `codex` shape only answers `format=2`.

### macOS widget

- Generic quota cards: several windows per account, two on Small, four on Medium, `+N` overflow.
- **Pick which quotas to show**: a new sheet ticks windows per provider and account; tick order is display order, and a stale tick is skipped instead of blanking the tile.
- One hue per provider (hashed for unknown ones), amber under 15% remaining.
- Two real fixes: read the kept report before refreshing (a failed refresh no longer blanks the widget), and support macOS 26's accented rendering (cards were becoming white slabs that swallowed the text).

### E-ink APK (1.2.6)

- Rebuilt around one hero window: oversized number, superscript unit, thick bar, relative countdown, then three summary rows; accounts with three or more windows get a page listing all of them, with pooled duplicates labelled (`7 天 · Gemini`).
- Fixes the divider striking through the reset line, mismatched baselines, the dead-end "+5 windows", the missing total, the triple "重置 未知", the double footer and the inconsistent branding.
- Units localized: `credits → 积分`, `5 hours → 5 小时`, `7 days → 7 天`.

### Version

- AICC 2.11.0, macOS Build 16; APK 1.2.6 (versionCode 12, same certificate as before, upgrades in place).

## 2.10.2 - 2026-10-04

### macOS

- **Fix desktop widgets stopping synchronization**: Compile configuration and refresh intents in both the containing app and widget extension, and package App Intents metadata matching each binary's Swift types. Restoring existing configurations under the containing app identity can now resolve the intent.
- **Build regression checks**: Validate configuration parameters, metric enums, background refresh and binary types in both bundles. Negative checks reject missing host metadata and mismatched type identifiers.
- **Version**: AICC 2.10.2, macOS Build 15. Existing widget configurations are preserved; Android remains unchanged.

## 2.10.1 - 2026-10-01

### macOS

- **Desktop widget redesign**: Equal-sized cards, native rounded surfaces and consistent numeric hierarchy for Small and Medium widgets, in both appearances and languages.
- **Less information**: Removes redundant branding, healthy status dots and W prefixes, and hides full secondary 5h quota. Active accounts use heavier type; manual refresh moves to the bottom right.
- **Failures and fallback**: Keeps reduced 5h percentages and cache, unavailable and sign-in notices. Multi-account views explicitly fall back to 5h when weekly quota is missing; summaries omit raw diagnostic codes.
- **Verification**: Visual checks cover 364 combinations and detect asymmetric tile bounds; the existing visual smoke now runs in Swift CI.
- **Version**: AICC 2.10.1, macOS Build 14; Android is unchanged.

## 2.10.0 - 2026-09-30

### macOS

- **OpenCodex Account Pool**: Reads the complete Codex pool with independent Weekly / 5h quota, reset times, reauthentication and cache state per account. Pinned mode prioritizes the active account; auto mode preserves source order without inventing an active account. Supports `AICC_CODEX_SOURCE=auto / opencodex / app-server`; once auto detects OpenCodex, temporary failures do not silently switch to the legacy single-account source.
- **Forced refresh and cache recovery**: Manual refresh forces pool quota collection, concurrent requests share collection work, and failures/timeouts preserve the last successful pool with explicit stale state. Startup uses normal collection. Legacy app-server and pool caches are isolated; request-ID registration races and duplicate quota requests are fixed.
- **Dashboard information hierarchy**: Keeps Codex quota prominent with full-width single-account cards, two-column dual cards and a two-column grid for larger pools. Adds Automatic / 1 / 2 / All display preferences while showing the real pool count. Compact multi-account cards hide Reset; a single card retains full Weekly Reset. Google keeps compact Weekly / 5h progress rows; WorkBuddy and DeepSeek become auxiliary cards, with no second-by-second freshness or repeated online text in healthy states and explicit text for failures.
- **OpenCodex controls**: Removes duplicate branding and reduces spacing around status, toggle and dashboard access while preserving control behavior.
- **Consistent multi-account widgets**: Keeps independent Small two-metric and Medium four-slot configuration. Uses the complete pool and shared resolver for pinned/auto selection. Display preferences travel through the shared snapshot, survive refreshes and remain compatible with older snapshots. Reset data stays intact while presentation is simplified; other services follow the same compact hierarchy.
- **Localization and regressions**: Completes English/Chinese account-display and widget text; covers pool selection, display modes, reauthentication, zero/unknown quota, cached state and shared preferences. Fixes flake8 formatting failures and validates all five CI jobs.
- **Version and distribution**: AICC 2.10.0, macOS Build 13. Uses the same ad-hoc signing distribution as v2.9.0 and is not Apple-notarized. Requires macOS 14+, Apple Silicon and Python 3.10+; Python is not included in the DMG.

### Android / Poke4S

- Android source and behavior are unchanged. Continue using `AICC-Poke4S-1.2.6.apk` from v2.9.0 (`1.2.6-pencil-home` / versionCode 12); no duplicate APK is published here.

## 2.9.0 - 2026-09-28

### macOS

- **Per-widget metric customization**: Upgraded macOS widgets to native `AppIntentConfiguration` and `AppIntentTimelineProvider` while preserving the exact `com.aieink.dashboard.menubar.widget` kind for seamless upgrade compatibility from 2.8.0; users can right-click any desktop widget → Edit "AICC" to customize displayed metrics (2 primary metrics for Small, 4 independent slots for Medium).
- **Unified presentation layer and adaptive cards**: Introduced `WidgetMetricOption` and `MetricCardView` to route between Quota cards (Codex / Google) and Balance cards (WorkBuddy / DeepSeek) across compact and spacious layouts; includes deterministic duplicate normalization and robust fallback handling while preserving the default 2.8.0 layout.
- **Full localization and test coverage**: Added localized resources for Chinese and English configuration labels; added tests for intent persistence/decoding, duplicate normalization, offline/stale/missing data handling, and automated visual regression across 112 environmental variations.
- **Backend lifecycle hardening**: Recovers from unexpected Codex worker exits, improves connecting timeout and readiness/health handling, and fixes bundled server lifecycle issues.

### Android / Poke4S

- Poke4S repeats broadcasts, validates every discovered AICC server, migrates a changed LAN address, and offers a chooser when multiple healthy servers respond.
- Discovery replies retain legacy fields and add protocol, stable host ID, instance ID, hostname, platform, and version. Existing clients remain compatible.
- Offline cache stays visibly marked OFFLINE and Google quota remains available. BOOX firmware rejects app-initiated display wakeups, so continuously visible live quotas require always-on mode.
- **Version**: AICC 2.9.0, macOS Build 12; Android versionCode 12 and versionName `1.2.6-pencil-home`.

## 2.8.0 - 2026-09-13

- **Google quota restructuring (weekly primary, 5h secondary)**: Added `collectors/google.py` to ingest and calculate `Gem (Weekly)` and `Gem` limit buckets from OpenCodex. Weekly quota serves as the primary visual metric with large percentage typography and progress bars, paired with secondary 5-hour indicators and independent reset timestamps. A depleted 5h burst window highlights in red, and missing weekly buckets fall back explicitly to labeled 5h views.
- **Full Widget integration for Google quota**: Native macOS Small and Medium widgets now display Google quota alongside Codex with matching visual hierarchy and layout standards. Fine-tuned spacing prevents status badges (such as `Cached`) from clipping labels.
- **Snapshot and data consistency**: Unified all presentation feeds through the backend `server.py` and `services/collector_manager.py` under `display_revision` hashing; retired redundant private polling in `OpenCodexController`. Both Menu Bar and desktop Widgets consume identical `WidgetDisplaySnapshot` states with robust offline and stale fallbacks.
- **DeepSeek balance reliability**: Retains last-known-good balances during transient network drops, timeouts, TLS/DNS failures, or API glitches instead of clearing balances to zero; automatically resumes live reporting upon recovery.
- **Refresh concurrency and generation isolation**: Coalesces concurrent forced refresh requests into single worker passes; enforces generation boundaries so that new forced attempts take over after timeouts and late-arriving responses never corrupt active state.
- **Version**: AICC 2.8.0, macOS Build 11. Android/Poke4S remains on `1.2.5-pencil-home` (versionCode 11).
## 2.7.1 - 2026-08-29

- **macOS Widget redesign**: Redesigned the Medium Widget into a balanced horizontal split layout. Codex weekly quota serves as the primary metric with centered large typography, real progress, reset time, and 5-hour quota; WorkBuddy points and DeepSeek balance are cleanly displayed on the right.
- **Widget presentation simplification**: Removed redundant header title, footer timestamps, and extra status text from the Medium Widget; preserved stable placeholders on error without leaking diagnostic details to the desktop, and kept the unobtrusive top-right refresh control.
- **Widget compatibility**: Preserved manual refresh, 15-minute timeline, last-success cache, and stale fallback; backward-compatible with 2.7.0 widget snapshot cache format.
- **macOS runtime consolidation**: Consolidated the production runtime around the DMG App, SMAppService, ServerManager, and the bundled Python server; retired legacy LaunchAgent production paths while preserving safe one-time migration.
- **Version**: AICC 2.7.1, macOS Build 10. Android/Poke4S remains on its independent `1.2.5-pencil-home` (versionCode 11) release.

## 2.7.0 - 2026-08-28 (Release Candidate)

- Added native macOS WidgetKit Small and Medium widgets; Small shows Codex/WorkBuddy and Medium shows Codex, WorkBuddy, DeepSeek, and System.
- Added manual timeline refresh and WidgetKit reload notifications on App launch and displayed-data changes. The Widget reads only the fixed `/api/status` endpoint, keeps the last successful snapshot as stale data when the server is unavailable, and shows placeholders on a first install without a cache.
- Fixed Codex quota parsing by classifying live `account/rateLimits/read` windows by duration while preserving multi-bucket limits, sparse weekly updates, and the legacy fallback when duration is absent.
- Closed the DMG runtime gaps: the production local endpoint is fixed at `127.0.0.1:8765`, and the bundled server's `aicc-server.log` and `aicc-server-error.log` are bounded to 1 MiB at startup without blocking server launch if maintenance fails. App/server build identity validation remains enabled to prevent stale backend reuse.
- Version: AICC 2.7.0, macOS Build 9. Android/Poke4S remains on its independent `1.2.5-pencil-home` version.

## 2.6.0 - 2026-08-27

- Added OpenCodex version checks, one-click updates, and post-update version/status refresh. Running OpenCodex shows a warning before an update because the proxy may restart briefly.
- Improved macOS menu-bar and Settings stability while preserving the System, Codex, WorkBuddy, DeepSeek, and OpenCodex status surfaces.
- Simplified the architecture by removing unused Provider, Manifest, and legacy compatibility paths while preserving real collectors and the Poke4S/Android `/api/status` contract.
- Version: AICC 2.6.0, macOS Build 5. Android/Poke4S was unchanged; the public Release contained macOS artifacts only.

## 2.5.0 - 2026-07-31

- Added the dynamic Provider Manifest v1 layer while preserving the existing `/api/status` contract and Android/Poke4S compatibility.
- Added dynamic macOS Provider cards, ordering, visibility controls, refresh actions, diagnostics, and restore-default-order support.
- Preserved the WorkBuddy 2.4.4 bridge, daemon RPC, account-usage fields, forced refresh, automatic recovery, and failure-cache behavior.
- Fixed status-bar left/right click routing: left-click opens the dashboard and right-click opens the native menu.
- Fixed Settings window lifecycle and AppKit close-time crashes; closing Settings no longer quits AICC.
- Fixed the Codex app-server initialization race and stale-cache health reporting so quota values refresh correctly.
- Configured the public update manifest at `https://raw.githubusercontent.com/easonwong2026-del/AICC/main/updates/aicc-update.json`.
- Unified the macOS, Python, and package version to 2.5.0.

## 2.4.4 - 2026-07-31

- Improved real WorkBuddy balance reads through the local 9223 CDP bridge, including safe API field aliases and restricted DOM fallback.
- Added safe balance diagnostics, bundled reconnect support, primary renderer selection, and one-time automatic bridge healing.
- Preserved the existing WorkBuddy balance fields, 120-second refresh, forced refresh, recovery, and failure-cache behavior.

## 2.4.3 - 2026-07-31

- Fixed WorkBuddy live-balance cache refresh and connected manual `force=true` refresh through the server.
- Added safe failure fallback, cross-device status compatibility, and single-flight refresh protection.

## 2.4.2 - 2026-07-29

- Fixed OpenCodex login-shell environment handling and protected detected executable paths from shell injection.
- Simplified OpenCodex lifecycle control while preserving direct status/version checks and post-action verification.

## Older releases

See the [Chinese changelog](CHANGELOG.md) for the complete historical release notes.
