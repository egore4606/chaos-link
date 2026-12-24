import { useEffect, useRef, useState } from 'react'
import type { Language, SettingsPatch, UpdateChannel } from './types'
import { Combo, Dialog, offerTitle, Switch, type Page } from './ui'
import { UpdateNotice } from './Update'

export function SettingsPage(page: Page) {
  const { state, t, lang, api, run } = page
  const { settings } = state
  const [checking, setChecking] = useState<'no' | 'now' | 'done' | 'failed'>('no')
  const [saved, setSaved] = useState('')
  const [deleting, setDeleting] = useState(false)
  const offer = state.updateAvailable && offerTitle(state.updateAvailable, t)
  const save = (patch: SettingsPatch) => void run(api.updateSettings(patch))
  const check = async () => {
    setChecking('now')
    // Being offline is no fault of the program, so it is said here and not in the error box.
    setChecking(await api.checkForUpdates(true).then(() => 'done' as const, () => 'failed' as const))
  }
  const choose = async (updateChannel: UpdateChannel) => { if (await run(api.updateSettings({ updateChannel }))) await check() }
  const flag = (name: 'startWithWindows' | 'autoStartRoom' | 'closeToTray' | 'checkUpdates') =>
    <Switch title={t.settings[name]} note={t.settings[`${name}Note`]} checked={settings[name]} onChange={next => save({ [name]: next })}/>
  return <div className="desk settings">
    <div>
      <section><h2>{t.settings.launch}</h2>{flag('startWithWindows')}{flag('autoStartRoom')}{flag('closeToTray')}</section>
      <section><h2>{t.settings.updates}</h2><UpdateNotice {...page}/>{flag('checkUpdates')}
        <div className="row"><span id="channel"><b>{t.settings.channel}</b><small>{t.settings.channelNote[settings.updateChannel]}</small></span>
          <div className="choice small" role="radiogroup" aria-labelledby="channel">{(['stable', 'beta'] as const).map(id => <label key={id}><input type="radio" name="channel" checked={settings.updateChannel === id} onChange={() => void choose(id)}/><span>{t.settings[id]}</span></label>)}</div></div>
        <div className="row"><span><b>{t.settings.version(state.appVersion)}</b>{checking === 'done' && <small role="status">{offer ?? t.settings.upToDate}</small>}{checking === 'failed' && <small role="status">{t.settings.checkFailed}</small>}</span>
          <button className="chip" disabled={checking === 'now'} onClick={() => void check()}>{checking === 'now' ? t.settings.checking : t.settings.checkNow}</button></div></section>
    </div>
    <div>
      <section><h2>{t.settings.emergency}</h2><Hotkey {...page}/></section>
      <section><h2>{t.settings.language}</h2><div className="choice" role="radiogroup" aria-label={t.settings.language}>{([['ru', 'Русский'], ['en', 'English']] as Array<[Language, string]>).map(([id, name]) => <label key={id}><input type="radio" name="language" checked={lang === id} onChange={() => save({ language: id })}/><span>{name}</span></label>)}</div></section>
      <section><h2>{t.settings.data}</h2>
        <div className="row"><span><b>{t.settings.diagnostics}</b><small role="status">{saved ? t.settings.saved(saved) : t.settings.diagnosticsNote}</small></span><button className="chip" onClick={() => void run(api.exportDiagnostics()).then(path => path && setSaved(path))}>{t.settings.save}</button></div>
        <div className="row"><span><b>{t.settings.deleteAll}</b><small>{t.settings.deleteAllNote}</small></span><button className="chip" onClick={() => setDeleting(true)}>{t.settings.delete}</button></div></section>
    </div>
    {deleting && <Dialog title={t.settings.deleteTitle} onCancel={() => setDeleting(false)} actions={<><button className="button main" onClick={() => { setDeleting(false); void run(api.deleteAllData()) }}>{t.settings.deleteConfirm}</button><button className="button" onClick={() => setDeleting(false)}>{t.cancel}</button></>}>{t.settings.deleteText}</Dialog>}
  </div>
}

/** Turns a key press into a shortcut the backend understands, or null if it cannot be one. */
export function shortcutFrom(event: Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey'>): string | null {
  const named: Record<string, string> = { Pause: 'Pause', ScrollLock: 'ScrollLock', Backspace: 'Backspace', Delete: 'Delete', Home: 'Home', End: 'End', PageUp: 'PageUp', PageDown: 'PageDown' }
  const key = /^F([1-9]|1[0-2])$/.test(event.code) ? event.code : /^(?:Key([A-Z])|Digit(\d))$/.exec(event.code)?.slice(1).join('') || named[event.code]
  const modifiers = [event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift'].filter(Boolean)
  return key && modifiers.length ? [...modifiers, key].join('+') : null
}

function Hotkey({ state, t, api, run }: Page) {
  const [listening, setListening] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!listening) return
    box.current?.focus()
    const listen = (event: KeyboardEvent) => {
      event.preventDefault()
      event.stopPropagation()
      const shortcut = shortcutFrom(event)
      if (shortcut) void run(api.updateSettings({ emergencyHotkey: shortcut }))
      if (shortcut || event.code === 'Escape') setListening(false)
    }
    const stop = () => setListening(false)
    window.addEventListener('keydown', listen, true)
    window.addEventListener('blur', stop)
    return () => { window.removeEventListener('keydown', listen, true); window.removeEventListener('blur', stop) }
  }, [listening, api, run])
  return <div ref={box} tabIndex={-1} className={listening ? 'hotkey listening' : 'hotkey'}>
    {listening ? <p role="status"><b>{t.settings.pressHotkey}</b><small>{t.settings.hotkeyRule}</small></p> : <><Combo keys={state.hotkey.shortcut}/><button className="chip" onClick={() => setListening(true)}>{t.settings.changeHotkey}</button></>}
    {!listening && (state.hotkey.conflict ? <p className="bad">{t.notices.hotkeyText(state.hotkey.shortcut)}</p> : <small>{t.settings.emergencyNote}</small>)}
  </div>
}
