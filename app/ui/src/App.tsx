import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { api } from './api'
import { EffectsPage } from './EffectsPage'
import { en, type Dictionary } from './i18n/en'
import { ru } from './i18n/ru'
import { JournalPage } from './JournalPage'
import { RoomPage } from './RoomPage'
import { SettingsPage } from './SettingsPage'
import type { AppState, EffectId, Language, MockScenario } from './types'
import { Combo, Dialog, offerTitle, type Page } from './ui'

type Tab = keyof Dictionary['tabs']
const TABS: Tab[] = ['room', 'effects', 'journal', 'settings']
const DICTIONARIES: Record<Language, Dictionary> = { ru, en }

export function App() {
  const [state, setState] = useState<AppState | null>(null)
  const [tab, setTab] = useState<Tab>('room')
  const [effect, setEffect] = useState<EffectId>('jump')
  const [problem, setProblem] = useState('')
  const [clock, setClock] = useState(() => Date.now())
  const offset = useRef(0)
  const hideProblem = useRef(0)

  const accept = useCallback((next: AppState) => { offset.current = next.serverTime - Date.now(); setClock(Date.now()); setState(next) }, [])
  const run = useCallback(async <T,>(command: Promise<T>): Promise<T | undefined> => {
    try {
      const result = await command
      // Commands answer with the new state; the matching event may still be on its way.
      if (result && typeof result === 'object' && 'roomStatus' in result) accept(result as unknown as AppState)
      return result
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
      window.clearTimeout(hideProblem.current)
      hideProblem.current = window.setTimeout(() => setProblem(''), 8000)
      return undefined
    }
  }, [accept])

  useEffect(() => {
    let stop = () => {}
    let gone = false
    // Listen first, then ask: nothing that happens in between can be missed.
    void api.onStateChanged(accept).then(unlisten => {
      if (gone) unlisten()
      else { stop = unlisten; void run(api.getAppState()) }
    })
    return () => { gone = true; stop() }
  }, [accept, run])
  useEffect(() => { const timer = window.setInterval(() => setClock(Date.now()), 500); return () => window.clearInterval(timer) }, [])
  useEffect(() => {
    // The browser menu (Reload, Print, Save as) has no place in an app; text fields keep theirs.
    const block = (event: MouseEvent) => { if (!(event.target instanceof HTMLInputElement)) event.preventDefault() }
    window.addEventListener('contextmenu', block)
    return () => window.removeEventListener('contextmenu', block)
  }, [])
  const lang = state?.settings.language
  useEffect(() => { if (lang) document.documentElement.lang = lang }, [lang])

  if (!state || !lang) return <p className="loading">{ru.loading}</p>
  const t = DICTIONARIES[lang]
  const page: Page = { state, t, lang, api, now: clock + offset.current, run }
  const kind = state.roomStatus.kind === 'online' && state.paused ? 'paused' : state.roomStatus.kind
  const friends = state.guests.filter(guest => !guest.isAdmin).length
  const canStop = (kind !== 'stopped' && kind !== 'error' && kind !== 'paused') || state.pendingTest !== null

  return <div className="app">
    {!state.settings.consentAccepted ? <Consent {...page}/> : <>
      <header className="top">
        <nav role="tablist">{TABS.map(name => <button key={name} role="tab" aria-selected={tab === name} onClick={() => setTab(name)}>{t.tabs[name]}</button>)}</nav>
        {tab !== 'room' && <button className={'pill ' + kind} onClick={() => setTab('room')}>{t.status.pill[kind]}{friends > 0 && <b>{friends}</b>}</button>}
        {canStop && <button className="button main stop" title={`${t.stopAllHint} (${state.hotkey.shortcut})`} onClick={() => void run(api.emergencyStop())}>{t.stopAll}</button>}
      </header>
      <main key={tab}>
        <Notices {...page} onHotkey={() => setTab('settings')}/>
        {tab === 'room' && <RoomPage {...page}/>}
        {tab === 'effects' && <EffectsPage {...page} selected={effect} onSelect={setEffect}/>}
        {tab === 'journal' && <JournalPage {...page}/>}
        {tab === 'settings' && <SettingsPage {...page}/>}
      </main>
    </>}
    {state.showTrayNotice && <Dialog title={t.closing.title} onCancel={() => void run(api.dismissTrayNotice())} actions={<>
      <button className="button main" onClick={() => void run(api.chooseCloseBehavior(true))}>{t.closing.tray}</button>
      <button className="button" onClick={() => void run(api.chooseCloseBehavior(false))}>{t.closing.quit}</button>
      <button className="button quiet" onClick={() => void run(api.dismissTrayNotice())}>{t.cancel}</button></>}>{t.closing.text}</Dialog>}
    {problem && <div className="toast" role="alert"><p><b>{t.failed}</b> {problem}</p><button onClick={() => setProblem('')}>{t.hide}</button></div>}
    {api.isMock && !new URLSearchParams(location.search).has('clean') && <MockBar/>}
  </div>
}

function Consent({ state, t, lang, api, run }: Page) {
  return <main className="consent"><div>
    <h1>{t.consent.title}</h1>
    <ol>{t.consent.items.map(([title, text]) => <li key={title}><h2>{title}</h2><p>{text}</p></li>)}</ol></div>
    <aside><h2>{t.consent.stop}</h2><Combo keys={state.hotkey.shortcut}/><p>{t.consent.stopText}</p></aside>
    <footer><button className="button main" onClick={() => void run(api.acceptConsent())}>{t.consent.accept}</button>
      <button className="link" onClick={() => void run(api.updateSettings({ language: lang === 'ru' ? 'en' : 'ru' }))}>{lang === 'ru' ? 'English' : 'Русский'}</button></footer>
  </main>
}

function Notices({ state, t, api, run, onHotkey }: Page & { onHotkey(): void }) {
  const { elevated, hotkey, corruptFiles, updateAvailable, legacyMigration: old } = state
  const [hiddenScreen, setHiddenScreen] = useState(false)
  const [hiddenUpdate, setHiddenUpdate] = useState('')
  const items: ReactNode[] = []
  const add = (id: string, tone: 'bad' | 'info', title: string, text: string, actions: ReactNode) =>
    items.push(<section key={id} className={'notice ' + tone}><div><b>{title}</b><p>{text}</p></div>{actions && <div className="actions">{actions}</div>}</section>)
  if (elevated.foregroundIsElevated && !elevated.appIsElevated) {
    add('elevated', 'bad', elevated.foregroundProcess === 'cs2.exe' ? t.notices.elevated : t.notices.elevatedOther, t.notices.elevatedText, <button className="chip" onClick={() => void run(api.restartAsAdministrator())}>{t.notices.restart}</button>)
  }
  else if (state.exclusiveFullscreen && !hiddenScreen) add('fullscreen', 'info', t.notices.fullscreen, t.notices.fullscreenText, <button className="chip" onClick={() => setHiddenScreen(true)}>{t.hide}</button>)
  if (hotkey.conflict) add('hotkey', 'bad', t.notices.hotkey, t.notices.hotkeyText(hotkey.shortcut), <button className="chip" onClick={onHotkey}>{t.notices.chooseHotkey}</button>)
  if (corruptFiles.length) add('corrupt', 'bad', t.notices.corrupt, t.notices.corruptText(corruptFiles.map(file => file.backupPath).join(', ')), <button className="chip" onClick={() => void run(api.dismissCorruptNotice())}>{t.hide}</button>)
  if (old && old.status !== 'dismissed') {
    const text = t.notices.migrationText(old.screamerImageCount, old.screamerSoundCount)
    const choices = <><button className="chip strong" onClick={() => void run(api.runLegacyMigration(true))}>{t.notices.migrate}</button><button className="chip" onClick={() => void run(api.runLegacyMigration(false))}>{t.notices.migrateOnly}</button><button className="chip" onClick={() => void run(api.dismissLegacyMigration())}>{t.notices.skip}</button></>
    if (old.status === 'available') add('old', 'info', t.notices.migration, text, choices)
    if (old.status === 'in_progress') add('old', 'info', t.notices.migrating, '', null)
    if (old.status === 'failed') add('old', 'bad', t.notices.migrationFailed, old.error ?? '', choices)
    if (old.status === 'completed') add('old', 'info', t.notices.migrated, '', <button className="chip" onClick={() => void run(api.dismissLegacyMigration())}>{t.hide}</button>)
  }
  if (updateAvailable && hiddenUpdate !== updateAvailable.version) add('update', 'info', offerTitle(updateAvailable, t), updateAvailable.backToStable ? t.notices.backToStableText : updateAvailable.beta ? t.notices.updateBetaText : t.notices.updateText, <><button className="chip strong" onClick={() => void run(api.openUpdatePage())}>{t.notices.download}</button><button className="chip" onClick={() => setHiddenUpdate(updateAvailable.version)}>{t.hide}</button></>)
  return items.length ? <div className="notices">{items}</div> : null
}

/** Only in a browser: switches between prepared states while working on the design. */
function MockBar() {
  const scenarios: MockScenario[] = ['first_start', 'stopped', 'starting', 'online', 'paused', 'reconnecting', 'error', 'elevated_game', 'fullscreen_game', 'hotkey_conflict', 'legacy_migration', 'update_and_corrupt', 'testing_effect', 'closing']
  return <select className="mock" aria-label="Mock" onChange={event => api.applyMockScenario?.(event.target.value as MockScenario)} defaultValue="online">{scenarios.map(name => <option key={name}>{name}</option>)}</select>
}
