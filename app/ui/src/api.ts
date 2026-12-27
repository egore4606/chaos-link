import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { createMockApi } from './mock'
import type {
  AppApi,
  AppState,
  EffectConfigPatch,
  EffectId,
  ScreamerFolderKind,
  SettingsPatch,
} from './types'

export const EVENT_APP_STATE_CHANGED = 'app-state-changed'

function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

function createTauriApi(): AppApi {
  return {
    isMock: false,
    getAppState: () => invoke<AppState>('get_app_state'),
    onStateChanged: async listener => {
      const unlisten = await listen<AppState>(EVENT_APP_STATE_CHANGED, event => {
        listener(event.payload)
      })
      return unlisten
    },
    acceptConsent: () => invoke<AppState>('accept_consent'),
    startRoom: () => invoke<AppState>('start_room'),
    stopRoom: () => invoke<AppState>('stop_room'),
    setPaused: (paused: boolean) => invoke<AppState>('set_paused', { paused }),
    emergencyStop: () => invoke<AppState>('emergency_stop'),
    regeneratePassword: () => invoke<AppState>('regenerate_password'),
    copyInvitationLink: () => invoke<void>('copy_invitation_link'),
    copyAdminLink: () => invoke<void>('copy_admin_link'),
    regenerateAdminLink: () => invoke<AppState>('regenerate_admin_link'),
    blockGuest: (guestId: string, seconds: number) =>
      invoke<AppState>('block_guest', { guestId, seconds }),
    unblockEntry: (blockId: string) => invoke<AppState>('unblock_entry', { blockId }),
    updateEffectConfig: (effectId: EffectId, patch: EffectConfigPatch) =>
      invoke<AppState>('update_effect_config', { effectId, patch }),
    testEffect: (effectId: EffectId) => invoke<AppState>('test_effect', { effectId }),
    cancelTestEffect: () => invoke<AppState>('cancel_test_effect'),
    updateSettings: (patch: SettingsPatch) => invoke<AppState>('update_settings', { patch }),
    openScreamerFolder: (kind: ScreamerFolderKind | 'ads') =>
      invoke<void>('open_screamer_folder', { kind }),
    chooseScreamerFolder: (kind: ScreamerFolderKind) =>
      invoke<AppState | null>('choose_screamer_folder', { kind }),
    refreshScreamerCounts: () => invoke<AppState>('refresh_screamer_counts'),
    exportDiagnostics: () => invoke<string | null>('export_diagnostics'),
    deleteAllData: () => invoke<void>('delete_all_data'),
    restartAsAdministrator: () => invoke<void>('restart_as_administrator'),
    checkForUpdates: (force: boolean) => invoke<AppState>('check_for_updates', { force }),
    openUpdatePage: () => invoke<void>('open_update_page'),
    installUpdate: () => invoke<AppState>('install_update'),
    runLegacyMigration: (removeOld: boolean) =>
      invoke<AppState>('run_legacy_migration', { removeOld }),
    dismissLegacyMigration: () => invoke<AppState>('dismiss_legacy_migration'),
    dismissCorruptNotice: () => invoke<AppState>('dismiss_corrupt_notice'),
    dismissTrayNotice: () => invoke<AppState>('dismiss_tray_notice'),
    chooseCloseBehavior: (toTray: boolean) => invoke<void>('choose_close_behavior', { toTray }),
    clearJournal: () => invoke<AppState>('clear_journal'),
  }
}

export const api: AppApi = isTauriRuntime() ? createTauriApi() : createMockApi()
