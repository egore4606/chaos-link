import { useEffect, useRef, useState, type ReactNode } from 'react'
import type { Dictionary } from './i18n/en'
import type { AppApi, AppState, EffectId, Language, UpdateInfo } from './types'

export type Group = 'move' | 'weapon' | 'screen'
/** Same order and colours as the keys friends see on the website. */
export const GROUPS: Array<[Group, EffectId[]]> = [
  ['move', ['jump', 'hold_ctrl', 'block_wasd', 'swap_wasd']],
  ['weapon', ['reload', 'silent_reload', 'knife', 'pistol', 'drop_weapon', 'random_buy', 'special_buy', 'block_lmb', 'spam_lmb', 'spam_rmb', 'grenade_feet']],
  ['screen', ['mouse_jerk', 'flash', 'screamer', 'fake_ad', 'roach', 'keyhole', 'message', 'footsteps']],
]

/** Every language of the app, each named in itself. */
export const LANGUAGES: Array<[Language, string]> = [['ru', 'Русский'], ['uk', 'Українська'], ['en', 'English']]

/** Everything a page needs. `run` performs a command and shows a message if it fails. */
export interface Page {
  state: AppState
  t: Dictionary
  lang: Language
  api: AppApi
  /** Current time on the backend's clock. */
  now: number
  run<T>(command: Promise<T>): Promise<T | undefined>
}

// Solid shapes with a heavy line, so they stay readable on a key pressed in a hurry.
const glyphs: Record<string, ReactNode> = {
  jump: <><path d="M12 2 4.5 10H9v6h6v-6h4.5z" fill="currentColor"/><path d="M4 21h16"/></>,
  hold_ctrl: <><path d="M12 17 4.5 9H9V3h6v6h4.5z" fill="currentColor"/><path d="M4 21h16"/></>,
  block_wasd: <><rect x="8.5" y="3" width="7" height="7" rx="1.5" fill="currentColor"/><rect x="1.5" y="13" width="6" height="7" rx="1.5" fill="currentColor"/><rect x="9" y="13" width="6" height="7" rx="1.5" fill="currentColor"/><rect x="16.500" y="13" width="6" height="7" rx="1.5" fill="currentColor"/></>,
  reload: <><path d="M19.500 14.500A8 8 0 1 1 18 6.700"/><path d="M20.500 2v7h-7z" fill="currentColor"/></>,
  knife: <><path d="M21 3c.5 6-3 11-9 13l-3-3z" fill="currentColor"/><path d="m8 12 4.500 4.500M9 15l-5.500 5.500"/></>,
  drop_weapon: <><path d="M2.500 4h18v4.500h-7L12 11H9.500l-1.500 4H3.500L5 8.500H2.500z" fill="currentColor"/><path d="M17 13v7m-3-3 3 3.500 3-3.500"/></>,
  block_lmb: <><path d="M11 2.500C7 3 5 6 5 10h6z" fill="currentColor"/><rect x="5" y="2.500" width="14" height="19" rx="7"/><path d="M5 10h14M12 2.500V10"/></>,
  grenade_feet: <><circle cx="10.500" cy="15" r="6.500" fill="currentColor"/><path d="M10.500 8V4.500h5M15.500 4.500c3 0 4.500 2 4.500 5"/></>,
  mouse_jerk: <><circle cx="9.500" cy="14.500" r="6"/><path d="M9.500 5.500v5m0 8v4M.8 14.500h4.700m8 0h4M14.500 9.500 21 3m-5.500 0H21v5.500"/></>,
  flash: <><circle cx="12" cy="12" r="4.500" fill="currentColor"/><path d="M12 1.500v3m0 15v3M1.500 12h3m15 0h3M4.600 4.600l2.100 2.100m10.600 10.600 2.100 2.100m0-14.800-2.100 2.100M6.700 17.300l-2.100 2.100"/></>,
  screamer: <><path d="M4 21V10.500a8 8 0 0 1 16 0V21l-3-2.500-2.500 2.500-2.500-2.500L9.500 21 7 18.500z" fill="currentColor"/><g fill="var(--key,#fff)" stroke="none"><circle cx="9" cy="9.500" r="1.500"/><circle cx="15" cy="9.500" r="1.500"/><ellipse cx="12" cy="14" rx="1.700" ry="2.300"/></g></>,
  swap_wasd: <path d="M3 7h4l9 10h5m-3.500-3.500L21 17l-3.500 3.500M3 17h4l2.500-2.800M13.500 9.800 16 7h5m-3.500-3.500L21 7l-3.500 3.500"/>,
  roach: <><ellipse cx="12" cy="14" rx="4" ry="7" fill="currentColor"/><path d="M8 11 3 8.500M8 14.500H2.500M8.500 18 4 21M16 11l5-2.500M16 14.500h5.500M15.500 18l4.500 3M10.500 7 8 2m5.500 5L16 2"/></>,
  fake_ad: <><path d="M3 9.500v5h4l9 5v-15l-9 5z" fill="currentColor"/><path d="m7.500 15.500 1.500 5.500M19.500 9a4 4 0 0 1 0 6"/></>,
  keyhole: <><rect x="3" y="2.500" width="18" height="19" rx="4" fill="currentColor"/><path d="M12 6.500a3.200 3.200 0 0 0-1.500 6L9 18h6l-1.500-5.500a3.200 3.200 0 0 0-1.500-6Z" fill="var(--key,#fff)" stroke="none"/></>,
  message: <><path d="M3 4h18v12.500H11L6 21v-4.500H3z" fill="currentColor"/><path d="M7.500 8.500h9M7.500 12h6" stroke="var(--key,#fff)"/></>,
  footsteps: <><g fill="currentColor"><ellipse cx="7.500" cy="8" rx="3" ry="4.500"/><ellipse cx="16.500" cy="12.500" rx="3" ry="4.500"/></g><path d="M6.500 16.500h2M15.500 21h2" strokeWidth="4"/></>,
  pistol: <><path d="M4 6.500h17v4.500H11L9 19.500H4.500L6.500 11H4z" fill="currentColor"/><path d="M10.500 14.500h3.500l1-3.500"/></>,
  spam_lmb: <><path d="M12 5.500c-3.500 0-6 2.500-6 6v.500h6z" fill="currentColor"/><rect x="6" y="5.500" width="12" height="16" rx="6"/><path d="M6 12h12M12 5.500V12M2.500 6.500 4.500 7.500M4.500 2.500 6 4.500M9 1.500v2"/></>,
  spam_rmb: <><path d="M12 5.500c3.500 0 6 2.500 6 6v.500h-6z" fill="currentColor"/><rect x="6" y="5.500" width="12" height="16" rx="6"/><path d="M6 12h12M12 5.500V12M21.500 6.500 19.500 7.500M19.500 2.500 18 4.500M15 1.500v2"/></>,
  silent_reload: <><path d="M3 9v6h4l5.500 4.500v-15L7 9z" fill="currentColor"/><path d="m16.500 9.500 5 5m0-5-5 5"/></>,
  special_buy: <><path d="M5 3h14v18l-3-2-2.500 2-2.500-2-2.500 2L5 19z" fill="currentColor"/><path d="m8.500 9.500 2.500 2.500 4.500-5M9 15.500h6" stroke="var(--key,#fff)"/></>,
  random_buy: <><path d="M2 4h3l2.500 11h11l2.500-8H6.200"/><path d="M6.500 7h14.500l-2.500 8h-11z" fill="currentColor"/><g fill="currentColor" stroke="none"><circle cx="9.500" cy="19.500" r="2.200"/><circle cx="17.500" cy="19.500" r="2.200"/></g></>,
  other: <path d="m13.500 1.500-9.500 13h7l-1 8 10-13h-7.500z" fill="currentColor"/>,
  download: <><path d="M12 3v11m-5-4.500 5 5 5-5"/><path d="M4 20h16"/></>,
  copy: <><rect x="8" y="8" width="13" height="13" rx="3" fill="currentColor"/><path d="M4.500 15.500H4a1.500 1.500 0 0 1-1.500-1.500V4.500A1.500 1.500 0 0 1 4 3h9.500A1.500 1.500 0 0 1 15 4.500V5"/></>,
  check: <path d="m4 12.500 5.500 5.500L20.500 6"/>,
  phone: <><rect x="6" y="2" width="12" height="20" rx="3" fill="currentColor"/><path d="M10.500 18.500h3" stroke="var(--key,#fff)"/></>,
  arrow: <path d="M4 12h15m-6-6 6 6-6 6"/>,
}
export function Icon({ name, size = 24 }: { name: string; size?: number }) {
  return <svg className="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.300" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{glyphs[name] ?? glyphs.other}</svg>
}

export function Combo({ keys }: { keys: string }) {
  const parts = keys.split('+')
  return <span className="combo" aria-label={keys}>{parts.map((key, i) => <kbd key={key} className={i === parts.length - 1 ? 'hot' : ''} aria-hidden="true">{key}</kbd>)}</span>
}

export function Switch({ checked, onChange, title, note }: { checked: boolean; onChange(next: boolean): void; title: string; note?: string }) {
  return <label className="row switch"><span><b>{title}</b>{note && <small>{note}</small>}</span>
    <input type="checkbox" role="switch" checked={checked} onChange={event => onChange(event.target.checked)}/><i aria-hidden="true"/>
  </label>
}

/** A number with minus and plus. Typing works too; the value is saved when the field is left. */
export function Stepper({ value, min, max, step, title, unit, t, onChange }: { value: number; min: number; max: number; step: number; title: string; unit: string; t: Dictionary; onChange(next: number): void }) {
  const [draft, setDraft] = useState(String(value))
  useEffect(() => setDraft(String(value)), [value])
  const save = (next: number) => {
    const fixed = Number.isFinite(next) ? Math.min(max, Math.max(min, Math.round(next))) : value
    setDraft(String(fixed))
    if (fixed !== value) onChange(fixed)
  }
  // 47 goes to 50 and 45, not to 52 and 42.
  const move = (direction: 1 | -1) => save(direction > 0 ? Math.floor(value / step) * step + step : Math.ceil(value / step) * step - step)
  return <div className="row"><span><b>{title}</b></span><span className="stepper">
    <button type="button" aria-label={`${title}: ${t.effects.less}`} disabled={value <= min} onClick={() => move(-1)}>−</button>
    <span><input inputMode="numeric" size={4} aria-label={title} value={draft} onChange={event => setDraft(event.target.value.replace(/\D/g, ''))}
      onBlur={() => save(draft === '' ? NaN : Number(draft))} onKeyDown={event => { if (event.key === 'Enter') event.currentTarget.blur() }}/>{unit}</span>
    <button type="button" aria-label={`${title}: ${t.effects.more}`} disabled={value >= max} onClick={() => move(1)}>+</button>
  </span></div>
}

export function Dialog({ title, onCancel, children, actions }: { title: string; onCancel(): void; children: ReactNode; actions: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => { const dialog = ref.current; if (dialog && !dialog.open) dialog.showModal() }, [])
  return <dialog ref={ref} aria-labelledby="dialog-title" onCancel={event => { event.preventDefault(); onCancel() }}>
    <h2 id="dialog-title">{title}</h2><p>{children}</p><div className="actions">{actions}</div>
  </dialog>
}

export function duration(ms: number, t: Dictionary): string {
  const seconds = Math.max(0, Math.ceil(ms / 1000))
  if (seconds < 60) return t.time.seconds(seconds)
  if (seconds < 3600) return seconds % 60 && seconds < 600 ? `${t.time.minutes(Math.floor(seconds / 60))} ${t.time.seconds(seconds % 60)}` : t.time.minutes(Math.round(seconds / 60))
  return t.time.hours(Math.round(seconds / 3600))
}
export function ago(ms: number, t: Dictionary): string {
  if (ms < 3000) return t.time.now
  return t.time.ago(ms < 60_000 ? t.time.seconds(Math.floor(ms / 1000)) : ms < 3_600_000 ? t.time.minutes(Math.floor(ms / 60_000)) : t.time.hours(Math.floor(ms / 3_600_000)))
}

export const offerTitle = (offer: UpdateInfo, t: Dictionary) =>
  (offer.backToStable ? t.notices.backToStable : offer.beta ? t.notices.updateBeta : t.notices.update)(offer.version)
