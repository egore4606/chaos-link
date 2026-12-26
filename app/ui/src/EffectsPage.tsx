import { useEffect } from 'react'
import { Scene, useHit } from './Scene'
import type { EffectId, EffectView, GrenadeTimings, ScreamerFolderKind } from './types'
import { duration, GROUPS, Icon, Stepper, Switch, type Page } from './ui'

export function EffectsPage(page: Page & { selected: EffectId; onSelect(id: EffectId): void }) {
  const { state, t, now, selected, onSelect } = page
  const [hit, play] = useHit()
  const byId = new Map(state.effects.map(effect => [effect.id, effect]))
  const current = byId.get(selected)
  const pick = (id: EffectId) => { onSelect(id); play(id) }
  const note = (effect: EffectView) => !effect.enabled ? t.effects.off : effect.activeUntil > now ? t.effects.active
    : effect.nextAvailableAt > now ? t.effects.wait(duration(effect.nextAvailableAt - now, t)) : effect.cooldownSeconds ? t.effects.every(duration(effect.cooldownSeconds * 1000, t)) : t.effects.noBreak
  return <div className="desk effects">
    <div className="pad">{GROUPS.map(([group, ids]) => <section key={group}><h2>{t.groups[group]}</h2>{ids.map(id => {
      const effect = byId.get(id)
      return effect && <button key={id} className={`key ${group}${effect.enabled ? '' : ' off'}`} aria-pressed={id === selected} onClick={() => pick(id)}><Icon name={id}/><span>{t.effects.names[id]}<small>{note(effect)}</small></span></button>
    })}</section>)}</div>
    {current && <Details {...page} effect={current} hit={hit}/>}
  </div>
}

function Details({ state, t, api, now, run, effect, hit }: Page & { effect: EffectView; hit: ReturnType<typeof useHit>[0] }) {
  const { id } = effect
  const testing = state.pendingTest
  const seconds = (value: number) => t.time.seconds(value).replace(/^\d+\s*/, '')
  return <section className="details" aria-label={t.effects.names[id]}>
    <div className="monitor"><Scene hit={hit} caption="" label={t.effects.scene}/></div>
    <h1>{t.effects.names[id]}</h1><p>{t.effects.about[id]}</p>
    <Switch title={t.effects.allowed} checked={effect.enabled} onChange={enabled => void run(api.updateEffectConfig(id, { enabled }))}/>
    <Stepper key={id + 'c'} t={t} title={t.effects.cooldown} unit={seconds(1)} min={0} max={3600} step={5} value={effect.cooldownSeconds} onChange={cooldownSeconds => void run(api.updateEffectConfig(id, { cooldownSeconds }))}/>
    {effect.supportsDuration && <Stepper key={id + 'd'} t={t} title={t.effects.duration} unit={seconds(1)} min={effect.minDurationSeconds} max={effect.maxDurationSeconds} step={1} value={effect.durationSeconds} onChange={durationSeconds => void run(api.updateEffectConfig(id, { durationSeconds }))}/>}
    {id === 'screamer' && <Folders state={state} t={t} api={api} run={run}/>}
    {id === 'fake_ad' && <div className="row"><span><b>{t.effects.ownAd}</b><small>{t.effects.ownAdNote}</small></span><button className="chip" onClick={() => void run(api.openScreamerFolder('ads'))}>{t.effects.openFolder}</button></div>}
    <div className="try">{testing
      ? <button className="button" onClick={() => void run(api.cancelTestEffect())}><strong>{t.effects.testing(Math.max(1, Math.ceil((testing.executeAt - now) / 1000)))}</strong>{t.effects.testCancel}</button>
      : <button className="button main" onClick={() => void run(api.testEffect(id))}>{t.effects.test}</button>}
      <small>{t.effects.testHint}</small></div>
    {id === 'grenade_feet' && <Timings state={state} t={t} api={api} run={run}/>}
    {id === 'random_buy' && <BuyPicker state={state} t={t} api={api} run={run}/>}
  </section>
}

const BUY_COLUMNS = [
  [11, 12, 13, 14],
  [21, 22, 23, 24, 25],
  [31, 32, 33, 34, 35],
  [41, 42, 43, 44, 45],
  [51, 52, 53, 54, 55],
] as const
const ALL_BUY_ITEMS = BUY_COLUMNS.flat()

/** Which cells of the CS2 buy menu `random_buy` may pick from, and how many per press. */
function BuyPicker({ state, t, api, run }: Pick<Page, 'state' | 't' | 'api' | 'run'>) {
  const buy = state.settings.buy
  const picked = new Set(buy.items)
  const save = (count: number, items: number[]) => void run(api.updateSettings({ buy: { count, items } }))
  const toggle = (code: number) => {
    if (picked.has(code)) {
      if (picked.size <= 1) return
      save(buy.count, buy.items.filter(item => item !== code))
    } else {
      save(buy.count, ALL_BUY_ITEMS.filter(item => item === code || picked.has(item)))
    }
  }
  return <div className="buy">
    <div className="row">
      <span><b>{t.effects.buyTitle}</b><small>{picked.size === 1 ? t.effects.buyOne : t.effects.buySelected(picked.size, ALL_BUY_ITEMS.length)}</small></span>
      <span><button type="button" className="chip" disabled={picked.size === ALL_BUY_ITEMS.length} onClick={() => save(buy.count, [...ALL_BUY_ITEMS])}>{t.effects.buyAll}</button></span>
    </div>
    <Stepper key="buy-count" t={t} title={t.effects.buyCount} unit="" min={1} max={5} step={1} value={buy.count} onChange={count => save(count, buy.items)}/>
    <div className="buy-grid">{BUY_COLUMNS.map((codes, col) => <div key={col} className="buy-col">
      <h3>{t.effects.buyColumns[col]}</h3>
      {codes.map((code, row) => {
        const on = picked.has(code)
        const label = col === 0 ? t.effects.buyEquipment[row] : col === 4 ? t.effects.buyGrenades[row] : String(row + 1)
        return <button key={code} type="button" aria-pressed={on} aria-label={col === 0 || col === 4 ? undefined : `${t.effects.buyColumns[col]} ${row + 1}`}
          onClick={() => toggle(code)}>{label}</button>
      })}
    </div>)}</div>
    <p className="hint">{t.effects.buyNote}</p>
  </div>
}

const STEPS: Array<keyof GrenadeTimings> = ['keyMs', 'drawMs', 'lookMs', 'crouchMs', 'aimMs', 'throwMs', 'standMs', 'releaseMs']

/** Every step of the grenade in the order it happens. */
function Timings({ state, t, api, run }: Pick<Page, 'state' | 't' | 'api' | 'run'>) {
  const timings = state.settings.grenadeTimings
  const total = STEPS.reduce((sum, step) => sum + timings[step], 0)
  return <div className="timings">
    <div className="row"><span><b>{t.effects.timings}</b><small>{t.effects.timingsNote((total / 1000).toFixed(1))}</small></span><span><button className="chip" onClick={() => void run(api.updateSettings({ grenadeTimings: {} }))}>{t.effects.resetTimings}</button></span></div>
    {STEPS.map(step => <Stepper key={step} t={t} title={t.effects.steps[step]} unit={t.effects.milliseconds} min={step === 'keyMs' || step === 'throwMs' ? 20 : 0} max={5000} step={50} value={timings[step]}
      onChange={value => void run(api.updateSettings({ grenadeTimings: { ...timings, [step]: value } }))}/>)}
  </div>
}

function Folders({ state, t, api, run }: Pick<Page, 'state' | 't' | 'api' | 'run'>) {
  const { imageCount, soundCount, imagesDir, soundsDir } = state.screamerFolders
  useEffect(() => {
    // The user adds files in Explorer, so count again whenever they come back.
    const refresh = () => void api.refreshScreamerCounts().catch(() => {})
    refresh()
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [api])
  const folder = (kind: ScreamerFolderKind, title: string, note: string, path: string) => <div className="row"><span title={path}><b>{title}</b><small>{note}</small></span><span>
    <button className="chip" onClick={() => void run(api.openScreamerFolder(kind))}>{t.effects.openFolder}</button><button className="chip" onClick={() => void run(api.chooseScreamerFolder(kind))}>{t.effects.chooseFolder}</button></span></div>
  return <>{folder('images', t.effects.images(imageCount), t.effects.imagesNote, imagesDir)}{folder('sounds', t.effects.sounds(soundCount), t.effects.soundsNote, soundsDir)}
    {!imageCount && <p className="hint">{t.effects.noMedia}</p>}</>
}
