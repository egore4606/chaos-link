export type Language = 'ru' | 'uk' | 'en'

/** Which releases the app offers. */
export type UpdateChannel = 'stable' | 'beta'

export type EffectId =
  | 'knife'
  | 'reload'
  | 'jump'
  | 'drop_weapon'
  | 'mouse_jerk'
  | 'hold_ctrl'
  | 'block_wasd'
  | 'block_lmb'
  | 'grenade_feet'
  | 'flash'
  | 'screamer'
  | 'swap_wasd'
  | 'roach'
  | 'fake_ad'
  | 'keyhole'
  | 'footsteps'
  | 'message'
  | 'pistol'
  | 'spam_lmb'
  | 'spam_rmb'
  | 'silent_reload'
  | 'random_buy'
  | 'special_buy'

export interface EffectConfig {
  enabled: boolean
  cooldownSeconds: number
  durationSeconds: number
}

export interface EffectView {
  id: EffectId
  defaultLabel: string
  category: string
  icon: string
  enabled: boolean
  cooldownSeconds: number
  durationSeconds: number
  supportsDuration: boolean
  minDurationSeconds: number
  maxDurationSeconds: number
  nextAvailableAt: number
  activeUntil: number
}

export type RoomStep =
  | 'starting_server'
  | 'starting_tunnel'
  | 'registering_room'
  | 'reconnecting_tunnel'
  | 're_registering_room'

export interface RoomError {
  code: string
  detail: string | null
}

export type RoomStatus =
  | { kind: 'stopped' }
  | { kind: 'starting'; step: RoomStep }
  | { kind: 'online'; startedAt: number }
  | { kind: 'reconnecting'; step: RoomStep; attempt: number; reason: string | null }
  | { kind: 'error'; error: RoomError }

export interface InvitationInfo {
  invitationUrl: string | null
  roomCode: string | null
  localRoom: string
  guestPassword: string
  tunnelUrl: string | null
  /** Gives a phone the host's rights. */
  adminUrl: string | null
}

export interface GuestInfo {
  id: string
  name: string
  joinedAt: number
  lastActionAt: number | null
  lastActionEffectId: EffectId | null
  blockedUntil: number
  blockedPermanently: boolean
  /** The host's own phone. */
  isAdmin: boolean
}

export interface BlockEntry {
  id: string
  name: string
  hasAddressBlock: boolean
  blockedUntil: number
  blockedPermanently: boolean
}

export interface JournalEntry {
  eventId: string
  timestamp: number
  actor: string
  effectId: string
  effectLabel: string
  status: string
  detail: string
}

export interface PendingTestInfo {
  effectId: EffectId
  executeAt: number
}

export interface ElevatedStatus {
  appIsElevated: boolean
  foregroundIsElevated: boolean
  foregroundProcess: string | null
}

export interface HotkeyStatus {
  shortcut: string
  registered: boolean
  conflict: boolean
  error: string | null
}

export interface UpdateInfo {
  version: string
  releaseUrl: string
  publishedAt: string | null
  /** A test build. */
  beta: boolean
  /** The normal version is older than the installed test build. */
  backToStable: boolean
  /** The app can install it itself. Otherwise only the release page helps. */
  canInstall: boolean
}

export type UpdateFailure = 'network' | 'damaged' | 'disk' | 'blocked'
export type UpdateProgress =
  | { kind: 'downloading'; percent: number }
  | { kind: 'installing' }
  | { kind: 'failed'; reason: UpdateFailure }

export interface CorruptFileNotice {
  fileName: string
  backupPath: string
  reason: string
}

export type MigrationStatus =
  | 'available'
  | 'in_progress'
  | 'completed'
  | 'failed'
  | 'dismissed'

export interface LegacyMigrationInfo {
  status: MigrationStatus
  installDir: string
  hasDirectorySecret: boolean
  roomCode: string | null
  hasGuestPassword: boolean
  screamerImageCount: number
  screamerSoundCount: number
  hasUninstaller: boolean
  error: string | null
}

export interface ScreamerFoldersInfo {
  imagesDir: string
  soundsDir: string
  imageCount: number
  soundCount: number
}

/** The steps of the grenade effect, one after another, in milliseconds. */
export interface GrenadeTimings {
  keyMs: number
  drawMs: number
  lookMs: number
  crouchMs: number
  aimMs: number
  throwMs: number
  standMs: number
  releaseMs: number
}

/** What `random_buy` may buy: cells of the buy menu written as column * 10 + row. */
export interface BuySettings {
  count: number
  items: number[]
}

export interface AppSettings {
  schemaVersion: number
  language: Language
  consentAccepted: boolean
  consentVersion: number
  startWithWindows: boolean
  autoStartRoom: boolean
  closeToTray: boolean
  trayExplained: boolean
  emergencyHotkey: string
  checkUpdates: boolean
  updateChannel: UpdateChannel
  lastUpdateCheckAt: number | null
  directoryUrl: string
  localRoom: string
  screamerImagesDir: string
  screamerSoundsDir: string
  legacyMigrationDone: boolean
  starterScreamers: number
  grenadeTimings: GrenadeTimings
  buy: BuySettings
  effects: Record<EffectId, EffectConfig>
}

export interface AppState {
  appVersion: string
  serverTime: number
  roomStatus: RoomStatus
  paused: boolean
  invitation: InvitationInfo
  guests: GuestInfo[]
  activeBlocks: BlockEntry[]
  effects: EffectView[]
  pendingTest: PendingTestInfo | null
  journal: JournalEntry[]
  settings: AppSettings
  screamerFolders: ScreamerFoldersInfo
  elevated: ElevatedStatus
  /** The game hides every other window. */
  exclusiveFullscreen: boolean
  hotkey: HotkeyStatus
  updateAvailable: UpdateInfo | null
  updateProgress: UpdateProgress | null
  legacyMigration: LegacyMigrationInfo | null
  corruptFiles: CorruptFileNotice[]
  showTrayNotice: boolean
}

export interface EffectConfigPatch {
  enabled?: boolean
  cooldownSeconds?: number
  durationSeconds?: number
}

export interface SettingsPatch {
  language?: Language
  startWithWindows?: boolean
  autoStartRoom?: boolean
  closeToTray?: boolean
  emergencyHotkey?: string
  checkUpdates?: boolean
  updateChannel?: UpdateChannel
  screamerImagesDir?: string
  screamerSoundsDir?: string
  /** Always the whole set: a missing step gets its default, so {} resets all. */
  grenadeTimings?: Partial<GrenadeTimings>
  buy?: BuySettings
}

export type ScreamerFolderKind = 'images' | 'sounds'

export type MockScenario =
  | 'first_start'
  | 'stopped'
  | 'starting'
  | 'online'
  | 'paused'
  | 'reconnecting'
  | 'error'
  | 'elevated_game'
  | 'fullscreen_game'
  | 'hotkey_conflict'
  | 'legacy_migration'
  | 'update_and_corrupt'
  | 'updating'
  | 'update_failed'
  | 'testing_effect'
  | 'closing'

export interface AppApi {
  readonly isMock: boolean
  getAppState(): Promise<AppState>
  onStateChanged(listener: (state: AppState) => void): Promise<() => void>
  acceptConsent(): Promise<AppState>
  startRoom(): Promise<AppState>
  stopRoom(): Promise<AppState>
  setPaused(paused: boolean): Promise<AppState>
  emergencyStop(): Promise<AppState>
  regeneratePassword(): Promise<AppState>
  copyInvitationLink(): Promise<void>
  copyAdminLink(): Promise<void>
  regenerateAdminLink(): Promise<AppState>
  blockGuest(guestId: string, seconds: number): Promise<AppState>
  unblockEntry(blockId: string): Promise<AppState>
  updateEffectConfig(effectId: EffectId, patch: EffectConfigPatch): Promise<AppState>
  testEffect(effectId: EffectId): Promise<AppState>
  cancelTestEffect(): Promise<AppState>
  updateSettings(patch: SettingsPatch): Promise<AppState>
  openScreamerFolder(kind: ScreamerFolderKind | 'ads'): Promise<void>
  chooseScreamerFolder(kind: ScreamerFolderKind): Promise<AppState | null>
  refreshScreamerCounts(): Promise<AppState>
  exportDiagnostics(): Promise<string | null>
  deleteAllData(): Promise<void>
  restartAsAdministrator(): Promise<void>
  checkForUpdates(force: boolean): Promise<AppState>
  openUpdatePage(): Promise<void>
  installUpdate(): Promise<AppState>
  runLegacyMigration(removeOld: boolean): Promise<AppState>
  dismissLegacyMigration(): Promise<AppState>
  dismissCorruptNotice(): Promise<AppState>
  /** Closes the question about closing without an answer. */
  dismissTrayNotice(): Promise<AppState>
  /** Answers it: stay in the tray or quit. The choice is remembered. */
  chooseCloseBehavior(toTray: boolean): Promise<void>
  clearJournal(): Promise<AppState>
  applyMockScenario?(scenario: MockScenario): void
}
