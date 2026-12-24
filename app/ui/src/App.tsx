import { useEffect, useState } from 'react'
import { api } from './api'
import { en, type Dictionary } from './i18n/en'
import { ru } from './i18n/ru'
import type { AppState, Language, MockScenario, RoomStatus } from './types'

type Tab = 'room' | 'effects' | 'journal' | 'settings'

const DICTIONARIES: Record<Language, Dictionary> = { ru, en }
const MOCK_SCENARIOS: MockScenario[] = [
  'first_start',
  'stopped',
  'starting',
  'online',
  'paused',
  'reconnecting',
  'error',
  'elevated_game',
  'hotkey_conflict',
  'legacy_migration',
  'update_and_corrupt',
  'testing_effect',
]

function formatClock(ts: number, lang: Language): string {
  return new Date(ts).toLocaleTimeString(lang === 'ru' ? 'ru-RU' : 'en-US', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}

function secondsLeft(targetMs: number, nowMs: number): number {
  return Math.max(0, Math.ceil((targetMs - nowMs) / 1000))
}

function roomStatusSummary(status: RoomStatus, paused: boolean, t: Dictionary): string {
  switch (status.kind) {
    case 'stopped':
      return t.room.status.stopped
    case 'starting':
      return `${t.room.status.starting}: ${t.room.steps[status.step]}`
    case 'online':
      return paused ? t.room.status.paused : t.room.status.online
    case 'reconnecting':
      return `${t.room.status.reconnecting}: ${t.room.steps[status.step]} (${t.room.attemptLabel} #${status.attempt})`
    case 'error':
      return `${t.room.status.error} (${status.error.code})`
  }
}

function errorLookup(code: string, t: Dictionary): { reason: string; hint: string } {
  const table = t.room.errors as Record<string, { reason: string; hint: string }>
  return table[code] ?? t.room.errors.unknown
}

export function App() {
  const [state, setState] = useState<AppState | null>(null)
  const [tab, setTab] = useState<Tab>('room')
  const [now, setNow] = useState(() => Date.now())
  const [offset, setOffset] = useState(0)
  const [actionError, setActionError] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const [hotkeyDraft, setHotkeyDraft] = useState('')
  const [exportPath, setExportPath] = useState<string | null>(null)
  const [updateCheckMsg, setUpdateCheckMsg] = useState<string | null>(null)
  const [confirmDelete, setConfirmDelete] = useState(false)

  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined

    const applySnapshot = (next: AppState) => {
      if (!active) return
      setState(next)
      setOffset(next.serverTime - Date.now())
      setHotkeyDraft(prev => (prev === '' ? next.settings.emergencyHotkey : prev))
    }

    api
      .getAppState()
      .then(applySnapshot)
      .catch(err => setActionError(String(err)))

    api
      .onStateChanged(next => {
        if (!active) return
        setState(next)
        setOffset(next.serverTime - Date.now())
      })
      .then(fn => {
        if (active) unlisten = fn
        else fn()
      })
      .catch(() => {})

    return () => {
      active = false
      if (unlisten) unlisten()
    }
  }, [])

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 250)
    return () => window.clearInterval(timer)
  }, [])

  useEffect(() => {
    if (state) {
      document.documentElement.lang = state.settings.language
      setHotkeyDraft(state.settings.emergencyHotkey)
    }
  }, [state?.settings.language, state?.settings.emergencyHotkey])

  const runAction = async (fn: () => Promise<unknown>) => {
    setActionError(null)
    try {
      const res = await fn()
      if (res && typeof res === 'object' && 'roomStatus' in res) {
        const next = res as AppState
        setState(next)
        setOffset(next.serverTime - Date.now())
      }
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err))
    }
  }

  if (!state) {
    return (
      <main>
        <p>{en.loading}</p>
        {actionError && <p role="alert">{actionError}</p>}
      </main>
    )
  }

  const t = DICTIONARIES[state.settings.language]
  const syncedNow = now + offset
  const isRoomRunning = state.roomStatus.kind !== 'stopped' && state.roomStatus.kind !== 'error'
  const isOnline = state.roomStatus.kind === 'online'

  const mockToolbar = api.isMock && api.applyMockScenario && (
    <aside aria-label={t.mock.toolbarTitle}>
      <strong>{t.mock.toolbarTitle}:</strong>{' '}
      {MOCK_SCENARIOS.map(scenario => (
        <button key={scenario} type="button" onClick={() => api.applyMockScenario!(scenario)}>
          {t.mock.scenarios[scenario]}
        </button>
      ))}
      <hr />
    </aside>
  )

  if (!state.settings.consentAccepted) {
    return (
      <main>
        {mockToolbar}
        <header>
          <h1>{t.appName}</h1>
          <label>
            {t.settings.languageLabel}:{' '}
            <select
              value={state.settings.language}
              onChange={e =>
                void runAction(() =>
                  api.updateSettings({ language: e.target.value as Language }),
                )
              }
            >
              <option value="ru">{t.languageName.ru}</option>
              <option value="en">{t.languageName.en}</option>
            </select>
          </label>
        </header>

        <section aria-labelledby="consent-title">
          <h2 id="consent-title">{t.consent.title}</h2>
          <p>{t.consent.intro}</p>
          <ul>
            {t.consent.items.map((item, idx) => (
              <li key={idx}>{item}</li>
            ))}
          </ul>
          <p>
            {t.consent.emergencyNote} <strong>{state.hotkey.shortcut}</strong>
          </p>
          {actionError && <p role="alert">{actionError}</p>}
          <button type="button" onClick={() => void runAction(() => api.acceptConsent())}>
            {t.consent.acceptButton}
          </button>
        </section>
      </main>
    )
  }

  return (
    <div>
      {mockToolbar}

      <header>
        <h1>
          {t.appName} <small>({t.versionLabel} {state.appVersion})</small>
        </h1>
        {state.elevated.appIsElevated && <p role="status">{t.banners.runningElevatedBadge}</p>}
        <div>
          <label>
            {t.settings.languageLabel}:{' '}
            <select
              value={state.settings.language}
              onChange={e =>
                void runAction(() =>
                  api.updateSettings({ language: e.target.value as Language }),
                )
              }
            >
              <option value="ru">{t.languageName.ru}</option>
              <option value="en">{t.languageName.en}</option>
            </select>
          </label>{' '}
          <button type="button" onClick={() => void runAction(() => api.emergencyStop())}>
            {t.room.emergencyStopButton} ({state.hotkey.shortcut})
          </button>
        </div>

        <nav aria-label="Primary">
          {(['room', 'effects', 'journal', 'settings'] as Tab[]).map(id => (
            <button
              key={id}
              type="button"
              aria-current={tab === id ? 'page' : undefined}
              disabled={tab === id}
              onClick={() => setTab(id)}
            >
              {t.tabs[id]}
            </button>
          ))}
        </nav>
      </header>

      <hr />

      {/* Global alerts and notices */}
      <section aria-label="Notices">
        {actionError && (
          <div role="alert">
            <strong>Error:</strong> {actionError}
          </div>
        )}

        {state.elevated.foregroundIsElevated && (
          <div role="alert">
            <h3>{t.banners.elevatedTitle}</h3>
            <p>{t.banners.elevatedBody}</p>
            {state.elevated.foregroundProcess && (
              <p>
                {t.banners.elevatedProcess}: <code>{state.elevated.foregroundProcess}</code>
              </p>
            )}
            <button
              type="button"
              onClick={() => void runAction(() => api.restartAsAdministrator())}
            >
              {t.banners.restartAdminButton}
            </button>
          </div>
        )}

        {state.hotkey.conflict && (
          <div role="alert">
            <h3>
              {t.banners.hotkeyConflictTitle}: <code>{state.hotkey.shortcut}</code>
            </h3>
            <p>{t.banners.hotkeyConflictBody}</p>
            {state.hotkey.error && <p>{state.hotkey.error}</p>}
          </div>
        )}

        {state.corruptFiles.length > 0 && (
          <div role="alert">
            <h3>{t.banners.corruptTitle}</h3>
            <p>{t.banners.corruptBody}</p>
            <ul>
              {state.corruptFiles.map((f, i) => (
                <li key={i}>
                  <code>{f.fileName}</code> → <code>{f.backupPath}</code> ({f.reason})
                </li>
              ))}
            </ul>
            <button
              type="button"
              onClick={() => void runAction(() => api.dismissCorruptNotice())}
            >
              {t.banners.dismissButton}
            </button>
          </div>
        )}

        {state.showTrayNotice && (
          <div role="status">
            <h3>{t.banners.trayNoticeTitle}</h3>
            <p>{t.banners.trayNoticeBody}</p>
            <button type="button" onClick={() => void runAction(() => api.dismissTrayNotice())}>
              {t.banners.dismissButton}
            </button>
          </div>
        )}

        {state.updateAvailable && (
          <div role="status">
            <h3>
              {t.banners.updateTitle}: v{state.updateAvailable.version}
            </h3>
            <p>{t.banners.updateBody}</p>
            <button type="button" onClick={() => void runAction(() => api.openUpdatePage())}>
              {t.banners.openDownloadPage}
            </button>
          </div>
        )}

        {state.legacyMigration && state.legacyMigration.status !== 'dismissed' && (
          <section aria-label={t.banners.migrationTitle}>
            <h3>{t.banners.migrationTitle}</h3>
            <p>{t.banners.migrationBody}</p>
            <p>
              <code>{state.legacyMigration.installDir}</code>
            </p>
            <ul>
              <li>
                {state.legacyMigration.hasDirectorySecret
                  ? t.banners.migrationSecretYes
                  : t.banners.migrationSecretNo}
              </li>
              {state.legacyMigration.roomCode && (
                <li>
                  {t.banners.migrationRoomCode}: <code>{state.legacyMigration.roomCode}</code>
                </li>
              )}
              <li>
                {t.banners.migrationScreamerCounts}: {state.legacyMigration.screamerImageCount}{' '}
                images, {state.legacyMigration.screamerSoundCount} sounds
              </li>
            </ul>
            {state.legacyMigration.status === 'in_progress' && (
              <p role="status">{t.banners.migrationInProgress}</p>
            )}
            {state.legacyMigration.status === 'completed' && (
              <p role="status">
                {t.banners.migrationCompleted}{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.dismissLegacyMigration())}
                >
                  {t.banners.dismissButton}
                </button>
              </p>
            )}
            {state.legacyMigration.status === 'failed' && (
              <p role="alert">
                {t.banners.migrationFailed} {state.legacyMigration.error}
              </p>
            )}
            {(state.legacyMigration.status === 'available' ||
              state.legacyMigration.status === 'failed') && (
              <div>
                {state.legacyMigration.hasUninstaller && (
                  <button
                    type="button"
                    onClick={() => void runAction(() => api.runLegacyMigration(true))}
                  >
                    {t.banners.migrationImportAndRemove}
                  </button>
                )}{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.runLegacyMigration(false))}
                >
                  {t.banners.migrationImportOnly}
                </button>{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.dismissLegacyMigration())}
                >
                  {t.banners.migrationSkip}
                </button>
              </div>
            )}
          </section>
        )}

        {state.pendingTest && (
          <div role="status">
            <strong>
              {t.effects.testCountdownPrefix}{' '}
              {secondsLeft(state.pendingTest.executeAt, syncedNow)} {t.effects.secondsSuffix}:{' '}
              {t.effects.names[state.pendingTest.effectId]}
            </strong>{' '}
            <button type="button" onClick={() => void runAction(() => api.cancelTestEffect())}>
              {t.effects.cancelTestButton}
            </button>
          </div>
        )}
      </section>

      <main>
        {tab === 'room' && (
          <>
            <section aria-labelledby="room-heading">
              <h2 id="room-heading">{t.room.heading}</h2>
              <p role="status">
                <strong>{roomStatusSummary(state.roomStatus, state.paused, t)}</strong>
              </p>

              {state.roomStatus.kind === 'error' && (
                <div role="alert">
                  <p>{errorLookup(state.roomStatus.error.code, t).reason}</p>
                  <p>{errorLookup(state.roomStatus.error.code, t).hint}</p>
                  {state.roomStatus.error.detail && (
                    <p>
                      <code>{state.roomStatus.error.detail}</code>
                    </p>
                  )}
                </div>
              )}

              <div>
                <button
                  type="button"
                  onClick={() =>
                    void runAction(() => (isRoomRunning ? api.stopRoom() : api.startRoom()))
                  }
                >
                  {isRoomRunning ? t.room.stopButton : t.room.startButton}
                </button>{' '}
                {isOnline && (
                  <button
                    type="button"
                    onClick={() => void runAction(() => api.setPaused(!state.paused))}
                  >
                    {state.paused ? t.room.resumeButton : t.room.pauseButton}
                  </button>
                )}{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.emergencyStop())}
                >
                  {t.room.emergencyStopButton}
                </button>
              </div>
            </section>

            <hr />

            <section aria-labelledby="invite-heading">
              <h2 id="invite-heading">{t.invitation.heading}</h2>
              {state.invitation.invitationUrl ? (
                <dl>
                  <dt>{t.invitation.linkLabel}</dt>
                  <dd>
                    <code>{state.invitation.invitationUrl}</code>
                  </dd>
                  <dt>{t.invitation.codeLabel}</dt>
                  <dd>
                    <code>{state.invitation.roomCode}</code>
                  </dd>
                  <dt>{t.invitation.passwordLabel}</dt>
                  <dd>
                    <code>{state.invitation.guestPassword}</code>
                  </dd>
                </dl>
              ) : (
                <>
                  <p>{t.invitation.notOnline}</p>
                  <p>
                    {t.invitation.passwordLabel}: <code>{state.invitation.guestPassword}</code>
                  </p>
                </>
              )}
              <div>
                <button
                  type="button"
                  disabled={!state.invitation.invitationUrl}
                  onClick={() =>
                    void runAction(async () => {
                      await api.copyInvitationLink()
                      setCopied(true)
                      window.setTimeout(() => setCopied(false), 2000)
                    })
                  }
                >
                  {copied ? t.invitation.copiedFeedback : t.invitation.copyLinkButton}
                </button>{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.regeneratePassword())}
                >
                  {t.invitation.newPasswordButton}
                </button>
              </div>
              <p>
                <small>{t.invitation.newPasswordNote}</small>
              </p>
            </section>

            <hr />

            <section aria-labelledby="guests-heading">
              <h2 id="guests-heading">
                {t.guests.heading} ({state.guests.length})
              </h2>
              {state.guests.length === 0 ? (
                <p>{t.guests.empty}</p>
              ) : (
                <table>
                  <thead>
                    <tr>
                      <th>{t.guests.columns.name}</th>
                      <th>{t.guests.columns.joinedAt}</th>
                      <th>{t.guests.columns.lastAction}</th>
                      <th>{t.guests.columns.status}</th>
                      <th>{t.guests.columns.actions}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {state.guests.map(guest => {
                      const blockedRem = guest.blockedPermanently
                        ? 0
                        : secondsLeft(guest.blockedUntil, syncedNow)
                      const isBlocked = guest.blockedPermanently || blockedRem > 0
                      return (
                        <tr key={guest.id}>
                          <td>{guest.name}</td>
                          <td>{formatClock(guest.joinedAt, state.settings.language)}</td>
                          <td>
                            {guest.lastActionAt && guest.lastActionEffectId
                              ? `${t.effects.names[guest.lastActionEffectId]} (${formatClock(guest.lastActionAt, state.settings.language)})`
                              : t.guests.noAction}
                          </td>
                          <td>
                            {guest.blockedPermanently
                              ? t.guests.statusBlockedPerm
                              : blockedRem > 0
                                ? `${t.guests.statusBlockedTemp} (${blockedRem} ${t.effects.secondsSuffix})`
                                : t.guests.statusActive}
                          </td>
                          <td>
                            <button
                              type="button"
                              onClick={() => void runAction(() => api.blockGuest(guest.id, 30))}
                            >
                              {t.guests.block30s}
                            </button>{' '}
                            <button
                              type="button"
                              onClick={() => void runAction(() => api.blockGuest(guest.id, -1))}
                            >
                              {t.guests.blockPermanent}
                            </button>{' '}
                            {isBlocked && (
                              <button
                                type="button"
                                onClick={() => void runAction(() => api.blockGuest(guest.id, 0))}
                              >
                                {t.guests.unblock}
                              </button>
                            )}
                          </td>
                        </tr>
                      )
                    })}
                  </tbody>
                </table>
              )}

              {state.activeBlocks.length > 0 && (
                <div>
                  <h3>{t.guests.activeBlocksHeading}</h3>
                  <ul>
                    {state.activeBlocks.map(block => {
                      const rem = block.blockedPermanently
                        ? 0
                        : secondsLeft(block.blockedUntil, syncedNow)
                      return (
                        <li key={block.id}>
                          {block.name}
                          {block.hasAddressBlock ? ` (${t.guests.addressBlockNote})` : ''} —{' '}
                          {block.blockedPermanently
                            ? t.guests.statusBlockedPerm
                            : `${rem} ${t.effects.secondsSuffix}`}{' '}
                          <button
                            type="button"
                            onClick={() => void runAction(() => api.unblockEntry(block.id))}
                          >
                            {t.guests.unblock}
                          </button>
                        </li>
                      )
                    })}
                  </ul>
                </div>
              )}
            </section>
          </>
        )}

        {tab === 'effects' && (
          <section aria-labelledby="effects-heading">
            <h2 id="effects-heading">{t.effects.heading}</h2>
            <table>
              <thead>
                <tr>
                  <th>{t.effects.enabledColumn}</th>
                  <th>{t.effects.nameColumn}</th>
                  <th>{t.effects.cooldownColumn}</th>
                  <th>{t.effects.durationColumn}</th>
                  <th>{t.effects.stateColumn}</th>
                  <th>{t.effects.testColumn}</th>
                </tr>
              </thead>
              <tbody>
                {state.effects.map(effect => {
                  const cdRem = secondsLeft(effect.nextAvailableAt, syncedNow)
                  const activeRem = secondsLeft(effect.activeUntil, syncedNow)
                  const isTestingThis = state.pendingTest?.effectId === effect.id
                  const testRem = isTestingThis
                    ? secondsLeft(state.pendingTest!.executeAt, syncedNow)
                    : 0
                  return (
                    <tr key={effect.id}>
                      <td>
                        <input
                          type="checkbox"
                          checked={effect.enabled}
                          aria-label={t.effects.names[effect.id]}
                          onChange={e =>
                            void runAction(() =>
                              api.updateEffectConfig(effect.id, { enabled: e.target.checked }),
                            )
                          }
                        />
                      </td>
                      <td>
                        <strong>{t.effects.names[effect.id]}</strong>{' '}
                        <small>
                          (<code>{effect.id}</code>)
                        </small>
                      </td>
                      <td>
                        <input
                          type="number"
                          min={0}
                          max={3600}
                          value={effect.cooldownSeconds}
                          onChange={e => {
                            const val = Number(e.target.value)
                            if (Number.isFinite(val)) {
                              void runAction(() =>
                                api.updateEffectConfig(effect.id, { cooldownSeconds: val }),
                              )
                            }
                          }}
                        />
                      </td>
                      <td>
                        {effect.supportsDuration ? (
                          <input
                            type="number"
                            min={effect.minDurationSeconds}
                            max={effect.maxDurationSeconds}
                            value={effect.durationSeconds}
                            onChange={e => {
                              const val = Number(e.target.value)
                              if (Number.isFinite(val)) {
                                void runAction(() =>
                                  api.updateEffectConfig(effect.id, { durationSeconds: val }),
                                )
                              }
                            }}
                          />
                        ) : (
                          t.effects.notApplicable
                        )}
                      </td>
                      <td>
                        {!effect.enabled
                          ? t.effects.stateDisabled
                          : activeRem > 0
                            ? `${t.effects.stateActive} (${activeRem} ${t.effects.secondsSuffix})`
                            : cdRem > 0
                              ? `${t.effects.stateCooldown} (${cdRem} ${t.effects.secondsSuffix})`
                              : t.effects.stateReady}
                      </td>
                      <td>
                        {isTestingThis ? (
                          <button
                            type="button"
                            onClick={() => void runAction(() => api.cancelTestEffect())}
                          >
                            {t.effects.cancelTestButton} ({testRem} {t.effects.secondsSuffix})
                          </button>
                        ) : (
                          <button
                            type="button"
                            onClick={() => void runAction(() => api.testEffect(effect.id))}
                          >
                            {t.effects.testButton}
                          </button>
                        )}
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </section>
        )}

        {tab === 'journal' && (
          <section aria-labelledby="journal-heading">
            <h2 id="journal-heading">
              {t.journal.heading} ({state.journal.length})
            </h2>
            <div>
              <button type="button" onClick={() => void runAction(() => api.clearJournal())}>
                {t.journal.clearButton}
              </button>
            </div>
            {state.journal.length === 0 ? (
              <p>{t.journal.empty}</p>
            ) : (
              <table>
                <thead>
                  <tr>
                    <th>{t.journal.columns.time}</th>
                    <th>{t.journal.columns.actor}</th>
                    <th>{t.journal.columns.effect}</th>
                    <th>{t.journal.columns.status}</th>
                    <th>{t.journal.columns.detail}</th>
                  </tr>
                </thead>
                <tbody>
                  {state.journal.map(entry => (
                    <tr key={entry.eventId}>
                      <td>{formatClock(entry.timestamp, state.settings.language)}</td>
                      <td>{entry.actor}</td>
                      <td>{entry.effectLabel}</td>
                      <td>{t.journal.statuses[entry.status] ?? entry.status}</td>
                      <td>{entry.detail}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        )}

        {tab === 'settings' && (
          <section aria-labelledby="settings-heading">
            <h2 id="settings-heading">{t.settings.heading}</h2>

            <fieldset>
              <legend>{t.settings.heading}</legend>
              <p>
                <label>
                  {t.settings.languageLabel}:{' '}
                  <select
                    value={state.settings.language}
                    onChange={e =>
                      void runAction(() =>
                        api.updateSettings({ language: e.target.value as Language }),
                      )
                    }
                  >
                    <option value="ru">{t.languageName.ru}</option>
                    <option value="en">{t.languageName.en}</option>
                  </select>
                </label>
              </p>

              <p>
                <label>
                  <input
                    type="checkbox"
                    checked={state.settings.startWithWindows}
                    onChange={e =>
                      void runAction(() =>
                        api.updateSettings({ startWithWindows: e.target.checked }),
                      )
                    }
                  />{' '}
                  {t.settings.startWithWindowsLabel}
                </label>
              </p>

              <p>
                <label>
                  <input
                    type="checkbox"
                    checked={state.settings.autoStartRoom}
                    onChange={e =>
                      void runAction(() =>
                        api.updateSettings({ autoStartRoom: e.target.checked }),
                      )
                    }
                  />{' '}
                  {t.settings.autoStartRoomLabel}
                </label>
              </p>

              <p>
                <label>
                  <input
                    type="checkbox"
                    checked={state.settings.closeToTray}
                    onChange={e =>
                      void runAction(() =>
                        api.updateSettings({ closeToTray: e.target.checked }),
                      )
                    }
                  />{' '}
                  {t.settings.closeToTrayLabel}
                </label>
              </p>

              <form
                onSubmit={e => {
                  e.preventDefault()
                  void runAction(() => api.updateSettings({ emergencyHotkey: hotkeyDraft }))
                }}
              >
                <label>
                  {t.settings.emergencyHotkeyLabel}:{' '}
                  <input
                    type="text"
                    value={hotkeyDraft}
                    onChange={e => setHotkeyDraft(e.target.value)}
                  />
                </label>{' '}
                <button type="submit">{t.settings.applyHotkeyButton}</button>
              </form>

              <p>
                <label>
                  <input
                    type="checkbox"
                    checked={state.settings.checkUpdates}
                    onChange={e =>
                      void runAction(() =>
                        api.updateSettings({ checkUpdates: e.target.checked }),
                      )
                    }
                  />{' '}
                  {t.settings.checkUpdatesLabel}
                </label>{' '}
                <button
                  type="button"
                  onClick={() =>
                    void runAction(async () => {
                      const next = await api.checkForUpdates(true)
                      setState(next)
                      setUpdateCheckMsg(next.updateAvailable ? null : t.settings.noUpdatesFeedback)
                    })
                  }
                >
                  {t.settings.checkUpdatesNowButton}
                </button>
                {updateCheckMsg && <span> {updateCheckMsg}</span>}
              </p>
            </fieldset>

            <fieldset>
              <legend>{t.settings.screamerHeading}</legend>
              <p>
                <strong>{t.settings.screamerImagesLabel}:</strong>{' '}
                <code>{state.screamerFolders.imagesDir}</code> ({state.screamerFolders.imageCount}{' '}
                {t.settings.filesCount}){' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.openScreamerFolder('images'))}
                >
                  {t.settings.openFolderButton}
                </button>{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.chooseScreamerFolder('images'))}
                >
                  {t.settings.chooseFolderButton}
                </button>
              </p>
              <p>
                <strong>{t.settings.screamerSoundsLabel}:</strong>{' '}
                <code>{state.screamerFolders.soundsDir}</code> ({state.screamerFolders.soundCount}{' '}
                {t.settings.filesCount}){' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.openScreamerFolder('sounds'))}
                >
                  {t.settings.openFolderButton}
                </button>{' '}
                <button
                  type="button"
                  onClick={() => void runAction(() => api.chooseScreamerFolder('sounds'))}
                >
                  {t.settings.chooseFolderButton}
                </button>
              </p>
              <button
                type="button"
                onClick={() => void runAction(() => api.refreshScreamerCounts())}
              >
                {t.settings.refreshCountsButton}
              </button>
            </fieldset>

            <fieldset>
              <legend>{t.settings.diagnosticsHeading}</legend>
              <p>
                <button
                  type="button"
                  onClick={() =>
                    void runAction(async () => {
                      const saved = await api.exportDiagnostics()
                      if (saved) setExportPath(saved)
                    })
                  }
                >
                  {t.settings.exportDiagnosticsButton}
                </button>
              </p>
              {exportPath && (
                <p role="status">
                  {t.settings.exportSuccessPrefix} <code>{exportPath}</code>
                </p>
              )}

              <div>
                {!confirmDelete ? (
                  <button type="button" onClick={() => setConfirmDelete(true)}>
                    {t.settings.deleteAllDataButton}
                  </button>
                ) : (
                  <div role="alert">
                    <p>{t.settings.deleteAllConfirmText}</p>
                    <button
                      type="button"
                      onClick={() => {
                        setConfirmDelete(false)
                        void runAction(() => api.deleteAllData())
                      }}
                    >
                      {t.settings.confirmDeleteButton}
                    </button>{' '}
                    <button type="button" onClick={() => setConfirmDelete(false)}>
                      {t.settings.cancelButton}
                    </button>
                  </div>
                )}
              </div>
            </fieldset>
          </section>
        )}
      </main>
    </div>
  )
}
