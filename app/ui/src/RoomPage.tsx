import qrcode from 'qrcode-generator'
import { useEffect, useMemo, useState } from 'react'
import { readEvent } from './events'
import { Scene, useHit } from './Scene'
import type { EffectId, GuestInfo } from './types'
import { ago, Combo, Dialog, duration, Icon, type Page } from './ui'

export function RoomPage(page: Page) {
  const { state } = page
  return <>
    <Status {...page}/>
    <div className="desk room">
      {state.invitation.invitationUrl
        ? <><Ticket {...page}/><div className="side"><Guests {...page}/><Feed {...page}/></div></>
        : <><div className="side"><Steps {...page}/><Brakes {...page}/></div><Demo {...page}/></>}
    </div>
  </>
}

// Calm effects only: no flash and no jumpscare without being asked.
const DEMO: EffectId[] = ['jump', 'reload', 'mouse_jerk', 'drop_weapon', 'hold_ctrl', 'block_lmb']

/** Until friends arrive, the drawn scene shows what they are going to do. */
function Demo({ t }: Page) {
  const [hit, play] = useHit()
  useEffect(() => {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    let next = 0
    const timer = window.setInterval(() => { if (!document.hidden) play(DEMO[next++ % DEMO.length]) }, 4500)
    return () => window.clearInterval(timer)
  }, [play])
  return <div className="monitor"><Scene hit={hit} caption={hit.id && t.effects.names[hit.id as EffectId]} label={t.effects.scene}/></div>
}

function Brakes({ state, t }: Page) {
  return <section className="brakes"><h2>{t.consent.stop}</h2><Combo keys={state.hotkey.shortcut}/><p>{t.consent.stopText}</p></section>
}

function Status({ state, t, api, now, run }: Page) {
  const [closing, setClosing] = useState(false)
  const { roomStatus: status, paused } = state
  const guests = state.guests.filter(guest => !guest.isAdmin)
  const kind = status.kind === 'online' && paused ? 'paused' : status.kind
  const close = () => { setClosing(true); void run(api.stopRoom()).finally(() => setClosing(false)) }
  const [reason, hint] = status.kind === 'error' ? t.errors[status.error.code] ?? t.errors.unknown : ['', '']
  const text = {
    stopped: t.status.stoppedText,
    starting: status.kind === 'starting' ? t.status.steps[status.step] : '',
    online: guests.length ? t.status.guests(guests.length) : t.status.alone,
    paused: t.status.pausedText,
    reconnecting: status.kind === 'reconnecting' ? `${t.status.steps[status.step]} ${status.attempt > 1 ? t.status.attempt(status.attempt) : ''}` : '',
    error: `${reason} ${hint}`,
  }[kind]
  const step = status.kind === 'starting' ? ['starting_server', 'starting_tunnel', 'registering_room'].indexOf(status.step) : -1
  const running = kind !== 'stopped' && kind !== 'error'
  return <section className={'status ' + kind}>
    <div aria-live="polite"><h1>{t.status[kind]}</h1><p>{text}
      {kind === 'online' && status.kind === 'online' && now - status.startedAt > 60_000 && <span> {duration(now - status.startedAt, t)}</span>}</p>
      {kind === 'starting' && <div className="pips" aria-hidden="true">{[0, 1, 2].map(i => <i key={i} className={i < step ? 'done' : i === step ? 'now' : ''}/>)}</div>}</div>
    <div className="actions">
      {!running && <button className="button main" onClick={() => void run(api.startRoom())}>{kind === 'error' ? t.room.retry : t.room.open}</button>}
      {kind === 'error' && status.kind === 'error' && status.error.code === 'update_required' && state.updateAvailable && <button className="button" onClick={() => void run(api.openUpdatePage())}>{t.notices.download}</button>}
      {kind === 'online' && <button className="button" onClick={() => void run(api.setPaused(true))}>{t.room.pause}</button>}
      {kind === 'paused' && <button className="button main" onClick={() => void run(api.setPaused(false))}>{t.room.resume}</button>}
      {running && <button className="button" disabled={closing} onClick={close}>{closing ? t.room.closing : kind === 'starting' ? t.cancel : t.room.close}</button>}
    </div>
  </section>
}

function Steps({ state, t }: Page) {
  const waiting = state.roomStatus.kind === 'starting' || state.roomStatus.kind === 'reconnecting'
  return <ol className="steps">{t.room.steps.map(([title, text], i) => <li key={title} className={waiting && i === 0 ? 'busy' : ''}><b>{i + 1}</b><div><h2>{title}</h2><p>{text}</p></div></li>)}</ol>
}

function Ticket({ state, t, api, run }: Page) {
  const [copied, setCopied] = useState(false)
  const [asking, setAsking] = useState(false)
  const [phone, setPhone] = useState(false)
  const { roomCode, guestPassword } = state.invitation
  const copy = async () => {
    if (await run(api.copyInvitationLink().then(() => true))) { setCopied(true); window.setTimeout(() => setCopied(false), 2000) }
  }
  const change = () => { setAsking(false); void run(api.regeneratePassword()) }
  return <section className="ticket">
    <dl><div><dt>{t.room.code}</dt><dd className="code big">{roomCode?.replace(/^(.{4})(.{4})$/, '$1 $2')}</dd></div>
      <div><dt>{t.room.password}</dt><dd className={guestPassword.length > 12 ? 'code long' : 'code'}>{guestPassword}</dd></div></dl>
    <button className="button main" onClick={() => void copy()}><Icon name={copied ? 'check' : 'copy'}/>{copied ? t.room.copied : t.room.copy}</button>
    <p>{t.room.copyNote}</p>
    {state.invitation.adminUrl && <button className="button wide" onClick={() => setPhone(true)}><Icon name="phone"/>{t.room.phone}</button>}
    {phone && state.invitation.adminUrl && <Phone url={state.invitation.adminUrl} t={t} api={api} run={run} onClose={() => setPhone(false)}/>}
    <button className="link" onClick={() => state.guests.length ? setAsking(true) : change()}>{t.room.newPassword}</button>
    {asking && <Dialog title={t.room.newPasswordTitle} onCancel={() => setAsking(false)} actions={<><button className="button main" onClick={change}>{t.room.newPassword}</button><button className="button" onClick={() => setAsking(false)}>{t.cancel}</button></>}>{t.room.newPasswordText}</Dialog>}
  </section>
}

/** The host's own way in. The code carries a separate password, so it is shown only on request. */
function Phone({ url, t, api, run, onClose }: Pick<Page, 't' | 'api' | 'run'> & { url: string; onClose(): void }) {
  const [copied, setCopied] = useState(false)
  const [size, path] = useMemo(() => {
    const code = qrcode(0, 'M')
    code.addData(url)
    code.make()
    const count = code.getModuleCount()
    let d = ''
    for (let y = 0; y < count; y++) for (let x = 0; x < count; x++) if (code.isDark(y, x)) d += `M${x} ${y}h1v1h-1z`
    return [count, d] as const
  }, [url])
  const copy = async () => { if (await run(api.copyAdminLink().then(() => true))) { setCopied(true); window.setTimeout(() => setCopied(false), 2000) } }
  return <Dialog title={t.room.phoneTitle} onCancel={onClose} actions={<><button className="button main" onClick={onClose}>{t.room.phoneClose}</button>
    <button className="button" onClick={() => void copy()}>{copied ? t.room.copied : t.room.phoneCopy}</button><button className="link" onClick={() => void run(api.regenerateAdminLink())}>{t.room.phoneChange}</button></>}>
    <span className="qr"><svg viewBox={`-3 -3 ${size + 6} ${size + 6}`} role="img" aria-label="QR" shapeRendering="crispEdges"><path d={path}/></svg><span>{t.room.phoneText}</span></span></Dialog>
}

function Guests({ state, t, api, now, run }: Page) {
  const here = new Set(state.guests.map(guest => guest.name.toLowerCase()))
  const gone = state.activeBlocks.filter(block => !here.has(block.name.toLowerCase()))
  const blockText = (item: { blockedUntil: number; blockedPermanently: boolean }) => item.blockedPermanently ? t.guests.blocked : t.guests.blockedFor(duration(item.blockedUntil - now, t))
  const about = (guest: GuestInfo) => guest.blockedUntil > now ? blockText(guest)
    : guest.lastActionAt && guest.lastActionEffectId ? t.guests.last(t.effects.names[guest.lastActionEffectId], ago(now - guest.lastActionAt, t)) : t.guests.idle
  return <section className="people"><h2>{t.guests.title}</h2>
    {!state.guests.length && <p>{t.guests.empty}</p>}
    <ul>{state.guests.map(guest => guest.isAdmin ? <li key={guest.id}><div><b>{t.guests.you}</b><small>{t.guests.youNote}</small></div></li> : <li key={guest.id} className={guest.blockedUntil > now ? 'blocked' : ''}><div><b>{guest.name}</b><small>{about(guest)}</small></div>
      {guest.blockedUntil > now
        ? <button className="chip" onClick={() => void run(api.blockGuest(guest.id, 0))}>{t.guests.unblock}</button>
        : <span><button className="chip" onClick={() => void run(api.blockGuest(guest.id, 30))}>{t.guests.mute}</button><button className="chip" onClick={() => void run(api.blockGuest(guest.id, -1))}>{t.guests.block}</button></span>}
    </li>)}</ul>
    {gone.length > 0 && <><h3>{t.guests.gone}</h3><ul>{gone.map(block => <li key={block.id} className="blocked"><div><b>{block.name}</b><small>{blockText(block)}</small></div><button className="chip" onClick={() => void run(api.unblockEntry(block.id))}>{t.guests.unblock}</button></li>)}</ul></>}
  </section>
}

function Feed({ state, t, now }: Page) {
  const events = state.journal.slice(0, 6).map(entry => readEvent(entry, t))
  if (!events.length) return null
  return <section className="feed"><h2>{t.feed}</h2><ul aria-live="polite">{events.map(event => <li key={event.id}><span><b>{event.who}</b> {event.what}{event.note && <em>{event.note}</em>}</span><time>{ago(now - event.at, t)}</time></li>)}</ul></section>
}
