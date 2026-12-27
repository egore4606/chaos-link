import { readEvent } from './events'
import type { Page } from './ui'

export function JournalPage({ state, t, lang, api, run }: Page) {
  const events = state.journal.map(entry => readEvent(entry, t))
  const result = { ok: t.journal.done, bad: t.journal.failed, wait: t.journal.sent }
  const clock = new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' })
  return <div className="desk journal">
    <header><div><h1>{t.journal.title}</h1><p>{events.length ? t.journal.note : t.journal.empty}</p></div>
      {events.length > 0 && <button className="button" onClick={() => void run(api.clearJournal())}>{t.journal.clear}</button>}</header>
    {events.length > 0 && <ul>{events.map(event => <li key={event.id} className={event.result}><time>{clock.format(event.at)}</time><b>{event.who}</b><span>{event.what}</span><small>{event.note ? `${result[event.result]}: ${event.note}` : result[event.result]}</small></li>)}</ul>}
  </div>
}
