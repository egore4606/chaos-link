import type {
  AppApi,
  AppSettings,
  AppState,
  EffectConfig,
  EffectConfigPatch,
  EffectId,
  EffectView,
  Language,
  GrenadeTimings,
  MockScenario,
  UpdateInfo,
  ScreamerFolderKind,
  SettingsPatch,
} from './types'

const GRENADE: GrenadeTimings = { keyMs: 50, drawMs: 1800, lookMs: 140, crouchMs: 150, aimMs: 2000, throwMs: 140, standMs: 150, releaseMs: 1850 }
const ALL_BUY_ITEMS = [11, 12, 13, 14, 21, 22, 23, 24, 25, 31, 32, 33, 34, 35, 41, 42, 43, 44, 45, 51, 52, 53, 54, 55]

const MOCK_BETA: UpdateInfo = {
  version: '9.1.0-beta.1',
  releaseUrl: 'https://github.com/egore4606/chaos-link/releases',
  publishedAt: null,
  beta: true,
  backToStable: false,
  canInstall: true,
}

const PERMANENT_BLOCK = 9007199254740991

const DEFAULT_EFFECTS_META: Array<{
  id: EffectId
  defaultLabel: string
  category: string
  icon: string
  cooldown: number
  duration: number
  supportsDuration: boolean
  minDuration: number
  maxDuration: number
}> = [
  { id: 'knife', defaultLabel: 'Достать нож', category: 'Быстрые действия', icon: 'knife', cooldown: 30, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'reload', defaultLabel: 'Перезарядка', category: 'Быстрые действия', icon: 'rotate-ccw', cooldown: 30, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'jump', defaultLabel: 'Прыжок', category: 'Быстрые действия', icon: 'arrow-up', cooldown: 30, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'drop_weapon', defaultLabel: 'Выбросить оружие', category: 'Быстрые действия', icon: 'trash-2', cooldown: 45, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'mouse_jerk', defaultLabel: 'Срыв прицела', category: 'Управление', icon: 'crosshair', cooldown: 45, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'hold_ctrl', defaultLabel: 'Присесть', category: 'Управление', icon: 'square-chevron-down', cooldown: 60, duration: 10, supportsDuration: true, minDuration: 1, maxDuration: 60 },
  { id: 'block_wasd', defaultLabel: 'Заблокировать WASD', category: 'Управление', icon: 'keyboard', cooldown: 75, duration: 4, supportsDuration: true, minDuration: 1, maxDuration: 60 },
  { id: 'block_lmb', defaultLabel: 'Зажать ЛКМ', category: 'Управление', icon: 'mouse-pointer-2', cooldown: 75, duration: 10, supportsDuration: true, minDuration: 1, maxDuration: 60 },
  { id: 'grenade_feet', defaultLabel: 'Граната под себя', category: 'Управление', icon: 'bomb', cooldown: 90, duration: 6, supportsDuration: false, minDuration: 6, maxDuration: 6 },
  { id: 'flash', defaultLabel: 'Белая вспышка', category: 'Экран и звук', icon: 'sun', cooldown: 45, duration: 3, supportsDuration: true, minDuration: 1, maxDuration: 30 },
  { id: 'screamer', defaultLabel: 'Скример', category: 'Экран и звук', icon: 'volume-2', cooldown: 90, duration: 3, supportsDuration: true, minDuration: 1, maxDuration: 30 },
  { id: 'swap_wasd', defaultLabel: 'Пьяные ноги', category: 'Управление', icon: 'shuffle', cooldown: 75, duration: 10, supportsDuration: true, minDuration: 1, maxDuration: 60 },
  { id: 'roach', defaultLabel: 'Таракан', category: 'Экран и звук', icon: 'bug', cooldown: 75, duration: 12, supportsDuration: true, minDuration: 3, maxDuration: 60 },
  { id: 'fake_ad', defaultLabel: 'Реклама', category: 'Экран и звук', icon: 'megaphone', cooldown: 90, duration: 12, supportsDuration: true, minDuration: 3, maxDuration: 30 },
  { id: 'keyhole', defaultLabel: 'Замочная скважина', category: 'Экран и звук', icon: 'key-round', cooldown: 75, duration: 8, supportsDuration: true, minDuration: 2, maxDuration: 30 },
  { id: 'footsteps', defaultLabel: 'Шаги за спиной', category: 'Экран и звук', icon: 'footprints', cooldown: 60, duration: 7, supportsDuration: true, minDuration: 3, maxDuration: 20 },
  { id: 'message', defaultLabel: 'Послание', category: 'Экран и звук', icon: 'message-square', cooldown: 45, duration: 5, supportsDuration: true, minDuration: 2, maxDuration: 15 },
  { id: 'pistol', defaultLabel: 'Достать пистолет', category: 'Быстрые действия', icon: 'pistol', cooldown: 30, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'spam_lmb', defaultLabel: 'Спам ЛКМ', category: 'Управление', icon: 'mouse-pointer-click', cooldown: 45, duration: 2, supportsDuration: true, minDuration: 1, maxDuration: 15 },
  { id: 'spam_rmb', defaultLabel: 'Спам ПКМ', category: 'Управление', icon: 'mouse-pointer-click', cooldown: 45, duration: 2, supportsDuration: true, minDuration: 1, maxDuration: 15 },
  { id: 'silent_reload', defaultLabel: 'Тихая перезарядка', category: 'Быстрые действия', icon: 'volume-x', cooldown: 60, duration: 5, supportsDuration: true, minDuration: 2, maxDuration: 12 },
  { id: 'random_buy', defaultLabel: 'Случайная закупка', category: 'Быстрые действия', icon: 'shopping-cart', cooldown: 60, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
  { id: 'special_buy', defaultLabel: 'Специальная закупка', category: 'Быстрые действия', icon: 'shopping-cart', cooldown: 60, duration: 0, supportsDuration: false, minDuration: 0, maxDuration: 0 },
]

function buildDefaultEffectConfigs(): Record<EffectId, EffectConfig> {
  const out = {} as Record<EffectId, EffectConfig>
  for (const m of DEFAULT_EFFECTS_META) {
    out[m.id] = {
      enabled: true,
      cooldownSeconds: m.cooldown,
      durationSeconds: m.duration,
    }
  }
  return out
}

function buildEffectViews(
  configs: Record<EffectId, EffectConfig>,
  cooldowns: Partial<Record<EffectId, number>> = {},
  active: Partial<Record<EffectId, number>> = {},
): EffectView[] {
  return DEFAULT_EFFECTS_META.map(m => ({
    id: m.id,
    defaultLabel: m.defaultLabel,
    category: m.category,
    icon: m.icon,
    enabled: configs[m.id].enabled,
    cooldownSeconds: configs[m.id].cooldownSeconds,
    durationSeconds: configs[m.id].durationSeconds,
    supportsDuration: m.supportsDuration,
    minDurationSeconds: m.minDuration,
    maxDurationSeconds: m.maxDuration,
    nextAvailableAt: cooldowns[m.id] ?? 0,
    activeUntil: active[m.id] ?? 0,
  }))
}

function defaultSettings(language: Language): AppSettings {
  return {
    schemaVersion: 2,
    language,
    consentAccepted: true,
    consentVersion: 1,
    startWithWindows: false,
    autoStartRoom: false,
    closeToTray: true,
    trayExplained: false,
    emergencyHotkey: 'Ctrl+Shift+F12',
    checkUpdates: true,
    updateChannel: 'stable',
    lastUpdateCheckAt: Date.now() - 3600_000,
    directoryUrl: 'https://chaos.egore4606.eu',
    localRoom: 'K7M2',
    screamerImagesDir: 'C:\\Users\\Player\\AppData\\Roaming\\ChaosLink\\screamer\\images',
    screamerSoundsDir: 'C:\\Users\\Player\\AppData\\Roaming\\ChaosLink\\screamer\\sounds',
    legacyMigrationDone: true,
    starterScreamers: 1,
    grenadeTimings: { ...GRENADE },
    buy: { count: 1, items: [...ALL_BUY_ITEMS] },
    effects: buildDefaultEffectConfigs(),
  }
}

function makeBaseState(language: Language): AppState {
  const settings = defaultSettings(language)
  return {
    appVersion: '1.1.0',
    serverTime: Date.now(),
    roomStatus: { kind: 'stopped' },
    paused: false,
    invitation: {
      invitationUrl: null,
      roomCode: null,
      localRoom: 'K7M2',
      guestPassword: 'ABCD2345',
      tunnelUrl: null,
      adminUrl: null,
    },
    guests: [],
    activeBlocks: [],
    effects: buildEffectViews(settings.effects),
    pendingTest: null,
    journal: [],
    settings,
    screamerFolders: {
      imagesDir: settings.screamerImagesDir,
      soundsDir: settings.screamerSoundsDir,
      imageCount: 7,
      soundCount: 7,
    },
    elevated: {
      appIsElevated: false,
      foregroundIsElevated: false,
      foregroundProcess: null,
    },
    exclusiveFullscreen: false,
    hotkey: {
      shortcut: 'Ctrl+Shift+F12',
      registered: true,
      conflict: false,
      error: null,
    },
    updateAvailable: null,
    updateProgress: null,
    legacyMigration: null,
    corruptFiles: [],
    showTrayNotice: false,
  }
}

function randomPassword(): string {
  const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'
  let out = ''
  for (let i = 0; i < 8; i++) {
    out += alphabet[Math.floor(Math.random() * alphabet.length)]
  }
  return out
}

export function createMockApi(): AppApi {
  const browserLang: Language =
    typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('ru')
      ? 'ru'
      : typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('uk') ? 'uk' : 'en'

  let state: AppState = makeBaseState(browserLang)
  const listeners = new Set<(next: AppState) => void>()
  let startTimers: number[] = []
  let testTimer: number | undefined

  const cloneState = (): AppState => structuredClone({ ...state, serverTime: Date.now() })

  const emit = () => {
    const snap = cloneState()
    for (const fn of listeners) fn(snap)
  }

  const clearTimers = () => {
    for (const t of startTimers) window.clearTimeout(t)
    startTimers = []
    if (testTimer !== undefined) {
      window.clearTimeout(testTimer)
      testTimer = undefined
    }
  }

  const makeOnlineState = (lang: Language): AppState => {
    const [first, second, third] = lang === 'ru' ? ['Егор', 'Макс', 'Спамер'] : lang === 'uk' ? ['Єгор', 'Макс', 'Спамер'] : ['Alex', 'Max', 'Spammer']
    const now = Date.now()
    const base = makeBaseState(lang)
    base.roomStatus = { kind: 'online', startedAt: now - 180_000 }
    base.invitation = {
      invitationUrl: `https://chaos.egore4606.eu/join#room=M4XK9Q2P&key=${base.invitation.guestPassword}`,
      roomCode: 'M4XK9Q2P',
      localRoom: 'K7M2',
      guestPassword: base.invitation.guestPassword,
      tunnelUrl: 'https://brave-fox-42.trycloudflare.com',
      adminUrl: 'https://chaos.egore4606.eu/join#room=M4XK9Q2P&admin=MOCKADMINPASSWORD234',
    }
    base.guests = [
      {
        id: 'g-1',
        name: first,
        joinedAt: now - 160_000,
        lastActionAt: now - 12_000,
        lastActionEffectId: 'jump',
        blockedUntil: 0,
        blockedPermanently: false,
        isAdmin: false,
      },
      {
        id: 'g-2',
        name: second,
        joinedAt: now - 95_000,
        lastActionAt: now - 40_000,
        lastActionEffectId: 'flash',
        blockedUntil: 0,
        blockedPermanently: false,
        isAdmin: false,
      },
      {
        id: 'g-3',
        name: third,
        joinedAt: now - 50_000,
        lastActionAt: now - 35_000,
        lastActionEffectId: 'screamer',
        blockedUntil: now + 25_000,
        blockedPermanently: false,
        isAdmin: false,
      },
    ]
    base.activeBlocks = [
      {
        id: 'blk-1',
        name: third,
        hasAddressBlock: true,
        blockedUntil: now + 25_000,
        blockedPermanently: false,
      },
    ]
    base.effects = buildEffectViews(
      base.settings.effects,
      { jump: now + 18_000, flash: now + 25_000 },
      { flash: now + 2_500 },
    )
    base.journal = [
      {
        eventId: 'evt-3',
        timestamp: now - 12_000,
        actor: first,
        effectId: 'jump',
        effectLabel: 'Прыжок',
        status: 'executed',
        detail: 'Выполнено: jump',
      },
      {
        eventId: 'evt-2',
        timestamp: now - 35_000,
        actor: 'Хозяин',
        effectId: 'user_block',
        effectLabel: `Блокировка: ${third}`,
        status: 'executed',
        detail: 'Пользователь заблокирован на 30 секунд',
      },
      {
        eventId: 'evt-1',
        timestamp: now - 40_000,
        actor: second,
        effectId: 'knife',
        effectLabel: 'Достать нож',
        status: 'failed',
        detail: 'Процесс cs2.exe не найден',
      },
    ]
    return base
  }

  const applyMockScenario = (scenario: MockScenario) => {
    clearTimers()
    const lang = state.settings.language
    const now = Date.now()
    switch (scenario) {
      case 'first_start': {
        const s = makeBaseState(lang)
        s.settings.consentAccepted = false
        state = s
        break
      }
      case 'stopped': {
        state = makeBaseState(lang)
        break
      }
      case 'starting': {
        const s = makeBaseState(lang)
        s.roomStatus = { kind: 'starting', step: 'starting_tunnel' }
        state = s
        break
      }
      case 'online': {
        state = makeOnlineState(lang)
        break
      }
      case 'paused': {
        const s = makeOnlineState(lang)
        s.paused = true
        // Passwords carried over from the old version are this long.
        s.invitation.guestPassword = 'ef01209ffc369afec777b620a12d1276'
        state = s
        break
      }
      case 'reconnecting': {
        const s = makeOnlineState(lang)
        s.roomStatus = {
          kind: 'reconnecting',
          step: 'reconnecting_tunnel',
          attempt: 2,
          reason: 'tunnel_exited',
        }
        s.invitation.tunnelUrl = null
        state = s
        break
      }
      case 'error': {
        const s = makeBaseState(lang)
        s.roomStatus = {
          kind: 'error',
          error: { code: 'cloudflared_missing', detail: 'resources/cloudflared.exe' },
        }
        state = s
        break
      }
      case 'elevated_game': {
        const s = makeOnlineState(lang)
        s.elevated = {
          appIsElevated: false,
          foregroundIsElevated: true,
          foregroundProcess: 'cs2.exe',
        }
        state = s
        break
      }
      case 'fullscreen_game': {
        state = makeOnlineState(lang)
        state.exclusiveFullscreen = true
        state.guests.push({ id: 'g-4', name: 'Хозяин', joinedAt: now, lastActionAt: null, lastActionEffectId: null, blockedUntil: 0, blockedPermanently: false, isAdmin: true })
        break
      }
      case 'hotkey_conflict': {
        const s = makeOnlineState(lang)
        s.hotkey = {
          shortcut: 'Ctrl+Shift+F12',
          registered: false,
          conflict: true,
          error: 'RegisterHotKey failed (Win32 error 1409)',
        }
        state = s
        break
      }
      case 'legacy_migration': {
        const s = makeBaseState(lang)
        s.settings.legacyMigrationDone = false
        s.legacyMigration = {
          status: 'available',
          installDir: 'C:\\Users\\Player\\AppData\\Local\\ChaosLink',
          hasDirectorySecret: true,
          roomCode: 'OLD7',
          hasGuestPassword: true,
          screamerImageCount: 4,
          screamerSoundCount: 3,
          hasUninstaller: true,
          error: null,
        }
        state = s
        break
      }
      case 'updating':
      case 'update_failed': {
        const s = makeOnlineState(lang)
        s.updateAvailable = MOCK_BETA
        s.updateProgress = scenario === 'updating' ? { kind: 'downloading', percent: 43 } : { kind: 'failed', reason: 'network' }
        state = s
        break
      }
      case 'update_and_corrupt': {
        const s = makeOnlineState(lang)
        s.updateAvailable = {
          version: '1.2.0',
          releaseUrl: 'https://github.com/egore4606/chaos-link/releases/tag/v1.2.0',
          publishedAt: '2026-12-24T00:00:00Z',
          beta: false,
          backToStable: false,
          canInstall: true,
        }
        s.corruptFiles = [
          {
            fileName: 'settings.json',
            backupPath: 'C:\\Users\\Player\\AppData\\Roaming\\ChaosLink\\settings.json.corrupt.1766530000',
            reason: 'EOF while parsing an object',
          },
        ]
        state = s
        break
      }
      case 'closing': {
        state = makeOnlineState(lang)
        state.showTrayNotice = true
        break
      }
      case 'testing_effect': {
        const s = makeOnlineState(lang)
        s.pendingTest = { effectId: 'screamer', executeAt: now + 3000 }
        state = s
        testTimer = window.setTimeout(() => {
          state.pendingTest = null
          state.journal.unshift({
            eventId: `mock-test-${Date.now()}`,
            timestamp: Date.now(),
            actor: 'Тест',
            effectId: 'screamer',
            effectLabel: 'Скример',
            status: 'executed',
            detail: 'Выполнено: screamer',
          })
          emit()
        }, 3000)
        break
      }
    }
    emit()
  }

  // Start in online state by default in browser so designer immediately sees full interface
  state = makeOnlineState(browserLang)

  return {
    isMock: true,
    applyMockScenario,

    async getAppState() {
      return cloneState()
    },

    async onStateChanged(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },

    async acceptConsent() {
      state.settings.consentAccepted = true
      emit()
      return cloneState()
    },

    async startRoom() {
      if (!state.settings.consentAccepted) {
        throw new Error('Consent must be accepted before starting a room')
      }
      clearTimers()
      state.roomStatus = { kind: 'starting', step: 'starting_server' }
      emit()
      startTimers.push(
        window.setTimeout(() => {
          state.roomStatus = { kind: 'starting', step: 'starting_tunnel' }
          emit()
        }, 350),
        window.setTimeout(() => {
          state.roomStatus = { kind: 'starting', step: 'registering_room' }
          emit()
        }, 700),
        window.setTimeout(() => {
          const online = makeOnlineState(state.settings.language)
          state.roomStatus = { kind: 'online', startedAt: Date.now() }
          state.invitation = {
            ...online.invitation,
            guestPassword: state.invitation.guestPassword,
            invitationUrl: `https://chaos.egore4606.eu/join#room=M4XK9Q2P&key=${state.invitation.guestPassword}`,
          }
          emit()
        }, 1100),
      )
      return cloneState()
    },

    async stopRoom() {
      clearTimers()
      state.roomStatus = { kind: 'stopped' }
      state.paused = false
      state.guests = []
      state.invitation.invitationUrl = null
      state.invitation.tunnelUrl = null
      state.pendingTest = null
      emit()
      return cloneState()
    },

    async setPaused(paused) {
      state.paused = paused
      state.journal.unshift({
        eventId: `mock-pause-${Date.now()}`,
        timestamp: Date.now(),
        actor: 'Хозяин',
        effectId: 'system_pause',
        effectLabel: paused ? 'Экстренная пауза' : 'Система возобновлена',
        status: 'executed',
        detail: paused ? 'Все эффекты остановлены' : 'Команды снова доступны',
      })
      emit()
      return cloneState()
    },

    async emergencyStop() {
      clearTimers()
      state.pendingTest = null
      state.paused = true
      state.journal.unshift({
        eventId: `mock-estop-${Date.now()}`,
        timestamp: Date.now(),
        actor: 'Хозяин',
        effectId: 'system_pause',
        effectLabel: 'Экстренная пауза',
        status: 'executed',
        detail: 'Все эффекты остановлены',
      })
      emit()
      return cloneState()
    },

    async regeneratePassword() {
      const pw = randomPassword()
      state.invitation.guestPassword = pw
      if (state.invitation.roomCode) {
        state.invitation.invitationUrl = `https://chaos.egore4606.eu/join#room=${state.invitation.roomCode}&key=${pw}`
      }
      state.guests = []
      state.journal.unshift({
        eventId: `mock-pw-${Date.now()}`,
        timestamp: Date.now(),
        actor: 'Хозяин',
        effectId: 'password_change',
        effectLabel: 'Пароль друзей',
        status: 'executed',
        detail: 'Password changed',
      })
      emit()
      return cloneState()
    },

    async copyInvitationLink() {
      const link = state.invitation.invitationUrl
      if (!link) throw new Error('Invitation link is not available yet')
      if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(link)
      }
    },

    async copyAdminLink() {
      const link = state.invitation.adminUrl
      if (!link) throw new Error('The link is not available yet')
      await navigator.clipboard?.writeText(link)
    },

    async regenerateAdminLink() {
      if (state.invitation.adminUrl) state.invitation.adminUrl = `https://chaos.egore4606.eu/join#room=${state.invitation.roomCode}&admin=${randomPassword()}${randomPassword()}`
      state.guests = state.guests.filter(guest => !guest.isAdmin)
      emit()
      return cloneState()
    },

    async blockGuest(guestId, seconds) {
      const now = Date.now()
      const guest = state.guests.find(g => g.id === guestId)
      if (!guest) throw new Error('Guest not found')
      if (seconds === 0) {
        guest.blockedUntil = 0
        guest.blockedPermanently = false
        state.activeBlocks = state.activeBlocks.filter(b => b.name !== guest.name)
      } else {
        const until = seconds === -1 ? PERMANENT_BLOCK : now + seconds * 1000
        guest.blockedUntil = until
        guest.blockedPermanently = seconds === -1
        state.activeBlocks = state.activeBlocks.filter(b => b.name !== guest.name)
        state.activeBlocks.push({
          id: `blk-${Date.now()}`,
          name: guest.name,
          hasAddressBlock: true,
          blockedUntil: until,
          blockedPermanently: seconds === -1,
        })
      }
      emit()
      return cloneState()
    },

    async unblockEntry(blockId) {
      const found = state.activeBlocks.find(b => b.id === blockId)
      state.activeBlocks = state.activeBlocks.filter(b => b.id !== blockId)
      if (found) {
        for (const g of state.guests) {
          if (g.name === found.name) {
            g.blockedUntil = 0
            g.blockedPermanently = false
          }
        }
      }
      emit()
      return cloneState()
    },

    async updateEffectConfig(effectId: EffectId, patch: EffectConfigPatch) {
      const cur = state.settings.effects[effectId]
      const meta = DEFAULT_EFFECTS_META.find(m => m.id === effectId)!
      if (patch.enabled !== undefined) cur.enabled = patch.enabled
      if (patch.cooldownSeconds !== undefined) {
        cur.cooldownSeconds = Math.max(0, Math.min(3600, Math.round(patch.cooldownSeconds)))
      }
      if (patch.durationSeconds !== undefined && meta.supportsDuration) {
        cur.durationSeconds = Math.max(
          meta.minDuration,
          Math.min(meta.maxDuration, Math.round(patch.durationSeconds)),
        )
      }
      state.effects = buildEffectViews(state.settings.effects)
      emit()
      return cloneState()
    },

    async testEffect(effectId: EffectId) {
      if (testTimer !== undefined) window.clearTimeout(testTimer)
      const meta = DEFAULT_EFFECTS_META.find(m => m.id === effectId)!
      state.pendingTest = { effectId, executeAt: Date.now() + 3000 }
      emit()
      testTimer = window.setTimeout(() => {
        state.pendingTest = null
        state.journal.unshift({
          eventId: `mock-test-${Date.now()}`,
          timestamp: Date.now(),
          actor: 'Тест',
          effectId,
          effectLabel: meta.defaultLabel,
          status: 'executed',
          detail: `Выполнено: ${effectId}`,
        })
        emit()
      }, 3000)
      return cloneState()
    },

    async cancelTestEffect() {
      if (testTimer !== undefined) {
        window.clearTimeout(testTimer)
        testTimer = undefined
      }
      state.pendingTest = null
      emit()
      return cloneState()
    },

    async updateSettings(patch: SettingsPatch) {
      if (patch.language !== undefined) state.settings.language = patch.language
      if (patch.startWithWindows !== undefined) state.settings.startWithWindows = patch.startWithWindows
      if (patch.autoStartRoom !== undefined) state.settings.autoStartRoom = patch.autoStartRoom
      if (patch.closeToTray !== undefined) state.settings.closeToTray = patch.closeToTray
      if (patch.checkUpdates !== undefined) {
        state.settings.checkUpdates = patch.checkUpdates
        if (!patch.checkUpdates) state.updateAvailable = null
      }
      if (patch.updateChannel !== undefined && patch.updateChannel !== state.settings.updateChannel) {
        state.settings.updateChannel = patch.updateChannel
        state.updateAvailable = null
      }
      if (patch.emergencyHotkey !== undefined) {
        const trimmed = patch.emergencyHotkey.trim()
        if (!trimmed.includes('+')) {
          throw new Error('Hotkey must include at least one modifier (Ctrl, Alt, Shift, or Win)')
        }
        state.settings.emergencyHotkey = trimmed
        const conflict = trimmed.toLowerCase() === 'ctrl+shift+f11'
        state.hotkey = {
          shortcut: trimmed,
          registered: !conflict,
          conflict,
          error: conflict ? 'Simulated conflict for Ctrl+Shift+F11' : null,
        }
      }
      if (patch.grenadeTimings) state.settings.grenadeTimings = { ...GRENADE, ...patch.grenadeTimings }
      if (patch.buy) {
        const items = ALL_BUY_ITEMS.filter(item => patch.buy!.items.includes(item))
        state.settings.buy = {
          count: Math.max(1, Math.min(5, Math.round(patch.buy.count))),
          items: items.length ? items : [...ALL_BUY_ITEMS],
        }
      }
      if (patch.screamerImagesDir !== undefined) {
        state.settings.screamerImagesDir = patch.screamerImagesDir
        state.screamerFolders.imagesDir = patch.screamerImagesDir
      }
      if (patch.screamerSoundsDir !== undefined) {
        state.settings.screamerSoundsDir = patch.screamerSoundsDir
        state.screamerFolders.soundsDir = patch.screamerSoundsDir
      }
      emit()
      return cloneState()
    },

    async openScreamerFolder(_kind: ScreamerFolderKind) {
      // No-op in browser mock
    },

    async chooseScreamerFolder(kind: ScreamerFolderKind) {
      const next =
        kind === 'images'
          ? 'D:\\ScreamerPack\\images'
          : 'D:\\ScreamerPack\\sounds'
      if (kind === 'images') {
        state.settings.screamerImagesDir = next
        state.screamerFolders.imagesDir = next
      } else {
        state.settings.screamerSoundsDir = next
        state.screamerFolders.soundsDir = next
      }
      emit()
      return cloneState()
    },

    async refreshScreamerCounts() {
      emit()
      return cloneState()
    },

    async exportDiagnostics() {
      return 'C:\\Users\\Player\\Downloads\\chaos-link-diagnostics-mock.zip'
    },

    async deleteAllData() {
      clearTimers()
      const fresh = makeBaseState(state.settings.language)
      fresh.settings.consentAccepted = false
      state = fresh
      emit()
    },

    async restartAsAdministrator() {
      state.elevated = {
        appIsElevated: true,
        foregroundIsElevated: false,
        foregroundProcess: null,
      }
      emit()
    },

    async checkForUpdates(_force: boolean) {
      state.settings.lastUpdateCheckAt = Date.now()
      state.updateAvailable = state.settings.updateChannel === 'beta'
        ? MOCK_BETA
        : null
      emit()
      return cloneState()
    },

    async openUpdatePage() {
      if (state.updateAvailable) {
        window.open(state.updateAvailable.releaseUrl, '_blank', 'noopener,noreferrer')
      }
    },

    async installUpdate() {
      for (let percent = 0; percent <= 100; percent += 20) {
        state.updateProgress = { kind: 'downloading', percent }
        emit()
        await new Promise(resolve => window.setTimeout(resolve, 150))
      }
      state.updateProgress = { kind: 'installing' }
      emit()
      return cloneState()
    },

    async runLegacyMigration(_removeOld: boolean) {
      if (!state.legacyMigration) return cloneState()
      state.legacyMigration = { ...state.legacyMigration, status: 'in_progress', error: null }
      emit()
      await new Promise(resolve => window.setTimeout(resolve, 600))
      state.legacyMigration = { ...state.legacyMigration, status: 'completed', error: null }
      state.settings.legacyMigrationDone = true
      emit()
      return cloneState()
    },

    async dismissLegacyMigration() {
      state.legacyMigration = null
      state.settings.legacyMigrationDone = true
      emit()
      return cloneState()
    },

    async dismissCorruptNotice() {
      state.corruptFiles = []
      emit()
      return cloneState()
    },

    async dismissTrayNotice() {
      state.showTrayNotice = false
      emit()
      return cloneState()
    },

    async chooseCloseBehavior(toTray) {
      state.settings.closeToTray = toTray
      state.settings.trayExplained = true
      state.showTrayNotice = false
      emit()
    },

    async clearJournal() {
      state.journal = []
      emit()
      return cloneState()
    },
  }
}
