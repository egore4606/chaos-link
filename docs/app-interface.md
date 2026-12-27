# Chaos Link Windows App — Frontend Interface Contract

This document defines the contract between the Rust / Tauri 2 backend (`app/src-tauri`) and the React 19 + TypeScript UI (`app/ui`).

## Architecture Rules

1. **Single snapshot + event stream**: The backend owns 100% of business logic, timers, room state, cooldowns, validation, persistence, and OS integration. The UI renders exclusively from one typed `AppState` snapshot fetched via `get_app_state` and updated via the `app-state-changed` event.
2. **Typed client**: All backend calls go through `app/ui/src/api.ts` (`export const api: AppApi`). Never call `invoke(...)` directly from components.
3. **Browser mock for Linux design work**: When `app/ui` runs in a regular browser (`npm run dev` in `app/ui` on Linux or macOS without Tauri), `api.ts` automatically loads `app/ui/src/mock.ts`. It simulates every command and exposes `api.applyMockScenario(scenario)` with 14 presets covering every UI state (first-start consent, stopped, starting, online with guests, paused, reconnecting, error, elevated game warning, game in exclusive fullscreen, hotkey conflict, legacy Inno migration, update + corrupt file notices, the closing question, and the 3-second test countdown).
4. **Localization**: All user-facing copy lives in one dictionary file per language:
   - `app/ui/src/i18n/en.ts` (defines the `Dictionary` type)
   - `app/ui/src/i18n/ru.ts` and `app/ui/src/i18n/uk.ts` (type-checked against `Dictionary`)
5. **Tray memory unloading**: When the user closes the window with `closeToTray: true`, the backend destroys the WebView window to free RAM while the game runs. When reopened from the tray (or a second launch), the WebView mounts fresh, calls `api.getAppState()`, and restores the full live state automatically.

---

## Working on the UI in a Browser (Linux / macOS / Windows)

```bash
cd app/ui
npm install
npm run dev
```

Open `http://localhost:1420`. Because `__TAURI_INTERNALS__` is absent in a normal browser, `api.isMock` is `true` and the mock scenario switcher is available in the bottom left corner (add `?clean` to the address to hide it).

`npm run build && npm test` clicks through the built interface in Chromium and checks that nothing is cut off at 760x560, 1040x740 and 1600x1000 in every language.

---

## Tauri Events

| Event Name | Payload Type | Description |
| --- | --- | --- |
| `app-state-changed` | `AppState` | Emitted whenever room status, guests, active blocks, cooldowns, journal entries, settings, elevation detection, hotkey status, update notice, migration status, or test countdown changes. |

---

## Tauri Commands

All commands are invoked via `app/ui/src/api.ts`. Argument keys follow Tauri's camelCase convention.

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `get_app_state` | — | `AppState` | Returns the current complete backend snapshot. |
| `accept_consent` | — | `AppState` | Persists first-start consent acceptance (`consentAccepted = true`). Required before `start_room` succeeds. |
| `start_room` | — | `AppState` | Starts local loopback server (`127.0.0.1`), `cloudflared.exe` in a Win32 Job Object, and registers the room on `chaos.egore4606.eu`. Fails if consent is not accepted. |
| `stop_room` | — | `AppState` | Cancels active effects, disconnects guests, withdraws room from website, terminates `cloudflared.exe`, stops local server. |
| `set_paused` | `{ paused: boolean }` | `AppState` | Pauses or resumes the room. Pausing immediately cancels all active effects and releases inputs. |
| `emergency_stop` | — | `AppState` | Immediately cancels all active/pending effects, releases all held keys/mouse buttons/hooks/overlays, and pauses the room. Same action as the global emergency hotkey (`Ctrl+Shift+F12` by default). |
| `regenerate_password` | — | `AppState` | Generates a new 8-character guest password, persists it via DPAPI, updates the invitation link, and disconnects all connected guests with WebSocket close code `1008` and reason `"Password changed"`. |
| `copy_invitation_link` | — | `void` | Copies the current full invitation link (`https://chaos.egore4606.eu/join#room=<code>&key=<password>`) to the system clipboard. Fails if room is not online. |
| `copy_admin_link` | — | `void` | Copies the link that opens the room with the host's rights (`…/join#room=<code>&admin=<secret>`). Fails if room is not online. |
| `regenerate_admin_link` | — | `AppState` | Replaces the host's secret and disconnects the host's phones. |
| `block_guest` | `{ guestId: string, seconds: number }` | `AppState` | Blocks/unblocks a connected guest by both name (case-insensitive) and IP (`/64` for IPv6). `seconds`: `30` (30 s), `-1` (until manually unblocked), `0` (unblock), or `1..3600`. |
| `unblock_entry` | `{ blockId: string }` | `AppState` | Removes a stored block entry from `activeBlocks` (works even after the guest disconnected). |
| `update_effect_config` | `{ effectId: EffectId, patch: EffectConfigPatch }` | `AppState` | Updates `enabled`, `cooldownSeconds` (`0..3600`), and/or `durationSeconds` (clamped to the effect's supported bounds) and persists settings. Disabled effects are removed from guest snapshots and rejected if triggered. |
| `test_effect` | `{ effectId: EffectId }` | `AppState` | Starts a 3-second countdown (`pendingTest`), then executes the effect natively and records the outcome in the journal. Works even while the room is stopped. |
| `cancel_test_effect` | — | `AppState` | Cancels an active 3-second effect test countdown before execution. |
| `update_settings` | `{ patch: SettingsPatch }` | `AppState` | Updates any subset of `language`, `startWithWindows` (syncs HKCU `Run`), `autoStartRoom`, `closeToTray`, `emergencyHotkey` (validates and re-registers global Win32 hotkey), `checkUpdates`, `updateChannel` (`'stable' \| 'beta'`, clears the current offer), `screamerImagesDir`, `screamerSoundsDir`, `grenadeTimings` (the eight steps of `grenade_feet` in ms, 0 to 5000, always the whole set: a missing step gets its default), `buy` (`{ count, items }`: 1..5 items per press and allowed CS2 buy-menu cells written as `column * 10 + row`; an empty list resets to all). |
| `open_screamer_folder` | `{ kind: 'images' \| 'sounds' \| 'ads' }` | `void` | Creates the folder if missing and opens it in Windows Explorer. |
| `choose_screamer_folder` | `{ kind: 'images' \| 'sounds' }` | `AppState \| null` | Opens a native folder picker dialog; saves and returns updated state or `null` if cancelled. |
| `refresh_screamer_counts` | — | `AppState` | Rescans configured screamer folders and updates `screamerFolders.imageCount` and `soundCount`. |
| `export_diagnostics` | — | `string \| null` | Opens a native Save dialog and writes a `.zip` containing `diagnostics.json`, `settings-sanitized.json`, and rotated `logs/*.log` with all secrets/passwords redacted. Returns saved path or `null` if cancelled. |
| `delete_all_data` | — | `void` | Stops room (withdrawing from website), removes HKCU autostart, deletes `%APPDATA%\ChaosLink` and `%LOCALAPPDATA%\ChaosLink-data`, and exits cleanly. |
| `restart_as_administrator` | — | `void` | Launches an elevated copy via UAC (`runas` with `--wait-pid`), then withdraws the room and exits the current instance cleanly. If UAC is cancelled, returns an error and leaves the current instance running. |
| `check_for_updates` | `{ force: boolean }` | `AppState` | Asks the GitHub Releases API for a newer version: `releases/latest` on the stable channel, the list with prereleases on the beta channel. When `force` is `false`, runs only if `settings.checkUpdates` is `true` and at most once per 24 hours (beta: once per hour); when `true`, a failed request is an error. A host who leaves the beta is offered the stable version even if it is older (`updateAvailable.backToStable`). Downloads nothing. |
| `open_update_page` | — | `void` | Opens `updateAvailable.releaseUrl` (validated `https://github.com/egore4606/chaos-link/...`) in the default browser. |
| `install_update` | — | `AppState` | Downloads `ChaosLink-Setup.exe` of the offered release into `%LOCALAPPDATA%\ChaosLink-data\updates`, checks its size and the SHA-256 that GitHub states for it, starts it and closes the app. Reports through `updateProgress`. Opens the release page when `updateAvailable.canInstall` is `false`. |
| `run_legacy_migration` | `{ removeOld: boolean }` | `AppState` | Copies and SHA-256-verifies screamer files from the old Inno Setup install (`%LOCALAPPDATA%\ChaosLink`), imports `DirectorySecret`, room code, guest password, and stored cooldowns into DPAPI/settings, and — only after every verification passes — runs the old Inno uninstaller if `removeOld` is `true`. |
| `dismiss_legacy_migration` | — | `AppState` | Hides the legacy migration banner and marks migration skipped/done. |
| `dismiss_corrupt_notice` | — | `AppState` | Clears `corruptFiles` notices from the current session. |
| `dismiss_tray_notice` | — | `AppState` | Closes the closing question without an answer; the window stays open and the question comes back next time. |
| `choose_close_behavior` | `toTray: boolean` | `void` | Answer to the closing question. Saves `closeToTray`, then closes the window or quits the app. |
| `clear_journal` | — | `AppState` | Clears the in-memory event journal (does not touch rotated log files on disk). |

---

## TypeScript Types

Authoritative source: `app/ui/src/types.ts` (mirrors `app/core/src/models.rs` with `camelCase` JSON serialization).

### Core Enums & Unions

- `Language`: `'ru' | 'en'`
- `EffectId`: `'knife' | 'reload' | 'jump' | 'drop_weapon' | 'mouse_jerk' | 'hold_ctrl' | 'block_wasd' | 'block_lmb' | 'grenade_feet' | 'flash' | 'screamer' | 'fake_ad' | 'roach' | 'swap_wasd' | 'keyhole' | 'message' | 'footsteps' | 'pistol' | 'spam_lmb' | 'spam_rmb' | 'silent_reload' | 'random_buy' | 'special_buy'`
- `RoomStep`: `'starting_server' | 'starting_tunnel' | 'registering_room' | 'reconnecting_tunnel' | 're_registering_room'`
- `RoomStatus`:
  - `{ kind: 'stopped' }`
  - `{ kind: 'starting'; step: RoomStep }`
  - `{ kind: 'online'; startedAt: number }`
  - `{ kind: 'reconnecting'; step: RoomStep; attempt: number; reason: string | null }`
  - `{ kind: 'error'; error: { code: string; detail: string | null } }`
- `MigrationStatus`: `'available' | 'in_progress' | 'completed' | 'failed' | 'dismissed'`
- `ScreamerFolderKind`: `'images' | 'sounds'`

### Snapshot (`AppState`)

```ts
export interface AppState {
  appVersion: string
  serverTime: number                  // Unix ms from backend for drift-free countdowns
  roomStatus: RoomStatus
  paused: boolean
  invitation: InvitationInfo          // invitationUrl, adminUrl, roomCode, localRoom, guestPassword, tunnelUrl
  guests: GuestInfo[]                 // id, name, joinedAt, lastActionAt, lastActionEffectId, blockedUntil, blockedPermanently, isAdmin (the host's phone)
  activeBlocks: BlockEntry[]          // id, name, hasAddressBlock, blockedUntil, blockedPermanently
  effects: EffectView[]               // all 23 effects: config + supportsDuration/bounds + nextAvailableAt + activeUntil
  pendingTest: PendingTestInfo | null // { effectId, executeAt } during 3-second countdown
  journal: JournalEntry[]             // newest-first, up to 500 entries
  settings: AppSettings               // persisted non-secret settings
  screamerFolders: ScreamerFoldersInfo // imagesDir, soundsDir, imageCount, soundCount
  elevated: ElevatedStatus            // appIsElevated, foregroundIsElevated, foregroundProcess, exclusiveFullscreen
  hotkey: HotkeyStatus                // shortcut, registered, conflict, error
  updateAvailable: UpdateInfo | null  // version, releaseUrl, publishedAt, beta, backToStable, canInstall
  updateProgress: UpdateProgress | null  // { kind: 'downloading', percent } | { kind: 'installing' } | { kind: 'failed', reason }
  legacyMigration: LegacyMigrationInfo | null
  corruptFiles: CorruptFileNotice[]   // quarantined corrupt settings/secrets notices
  showTrayNotice: boolean             // first press of the close button: ask whether to stay in the tray or quit
}
```

### Room Error Codes

The backend emits structured `RoomError.code` values so the UI renders localized explanations and recovery guidance from `i18n/{ru,en}.ts`:

- `cloudflared_missing`
- `invalid_directory_url`
- `invalid_directory_secret`
- `server_bind_failed`
- `tunnel_spawn_failed`
- `update_required`
- `http_client_error`

### Countdown Synchronization

All timestamps (`serverTime`, `nextAvailableAt`, `activeUntil`, `blockedUntil`, `pendingTest.executeAt`, `joinedAt`, `lastActionAt`, `journal[].timestamp`) are Unix epoch milliseconds. Compute `offset = state.serverTime - Date.now()` on each snapshot and compare target timestamps against `Date.now() + offset` so countdowns remain accurate even if system clocks skew.

---

## The host's phone

The website opens a WebSocket with `role=admin` and authorizes with the host's own secret, never with the friends' password. Snapshots for this role carry an extra `admin` part: `effects` (all 23 with settings), `blocks`, `invitationUrl` and `warning` (`gameIsElevated`, `exclusiveFullscreen` or `null`). Friends never receive it.

Commands are `{ type: 'admin', action, … }`: `pause { paused }`, `stop`, `block { userId, seconds }`, `unblock { blockId }`, `effect { effectId, enabled?, cooldownSeconds?, durationSeconds? }`. From any other role they are refused with `admin_required`.

The `message` effect needs `{ type: 'trigger', effectId: 'message', text }`. The text is reduced to one line of at most 80 characters without control and direction characters; an empty one is refused with `text_required`.

The `special_buy` effect needs `{ type: 'trigger', effectId: 'special_buy', items: [42, 51] }`: cells of the buy menu as column * 10 + row, at most 8, each once. Without a valid cell it is refused with `items_required`.

## The player's keys

`app/core/src/keys.rs` lays the player's `userdata/<account>/730/local/cfg/cs2_user_keys_0_slot0.vcfg` over the defaults of CS2 and reads it anew for every effect. The files are never written. Buying also needs `cl_buywheel_nonumberpurchasing` to be off. Whether the buy menu is open is told by the mouse cursor, which CS2 shows only over menus.

## Drawing over a fullscreen game

Windows shows no window above a game in exclusive fullscreen. For full-screen pictures the app minimizes the game, shows the picture and restores the game (`win32/fullscreen.rs`). The cockroach and the keyhole make no sense without the game behind them, so they fail with an explanation. In borderless mode nothing is minimized.

## Updating from inside the app

Nothing is downloaded before the host presses the button. Only `https://github.com/egore4606/chaos-link/releases/download/` is accepted, only with HTTPS, and a file with a wrong size or checksum is never started. The checksum comes from GitHub as well: it proves that the file arrived whole, not who built it. The installer runs with `/P /UPDATE /R`, so it only shows its progress and starts the app again. If a room was open, the new version gets `--resume-room` and opens it under the same code. The next start removes the used installer.

## Stable and beta releases

A tag like `v1.1.0` becomes a normal release with the text from `docs/release-notes.md`, a tag like `v1.1.0-beta.1` a GitHub prerelease. The version is written only in `app/src-tauri/tauri.conf.json` and must match the tag. A test build comes out by itself: `.github/workflows/beta.yml` builds every push to `feat/new-effects` whose version has no release yet and publishes it with the text from `docs/beta-notes.md`. So raising that version releases a beta, and a tag with `-` does not start the release workflow. Installed copies on the stable channel never see prereleases. Settings written by a newer test build stay readable: unknown fields and effects are skipped.
