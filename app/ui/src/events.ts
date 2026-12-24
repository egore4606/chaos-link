import type { Dictionary } from './i18n/en'
import type { EffectId, JournalEntry } from './types'
import { duration } from './ui'

export interface Event { id: string; at: number; who: string; what: string; result: 'ok' | 'bad' | 'wait'; note: string }

/** The backend writes its log in Russian for the website; this turns entries into the chosen language. */
export function readEvent(entry: JournalEntry, t: Dictionary): Event {
  const actors: Record<string, string> = { 'Хозяин': t.journal.you, 'Тест': t.journal.test, 'Горячая клавиша': t.journal.hotkey }
  const event: Event = { id: entry.eventId, at: entry.timestamp, who: actors[entry.actor] ?? entry.actor, what: entry.effectLabel, result: 'ok', note: '' }
  if (entry.effectId === 'system_pause') {
    return { ...event, what: entry.effectLabel === 'Система возобновлена' ? t.journal.resumed : t.journal.paused }
  }
  if (entry.effectId === 'user_block') {
    const name = entry.effectLabel.replace(/^Блокировка: /, '')
    const seconds = /на (\d+) секунд/.exec(entry.detail)
    return { ...event, what: seconds ? t.journal.blockedFor(name, duration(Number(seconds[1]) * 1000, t)) : entry.detail.includes('разблокирован') ? t.journal.unblocked(name) : t.journal.blockedForever(name) }
  }
  event.what = t.effects.names[entry.effectId as EffectId] ?? entry.effectLabel
  // "Послание: Обернись" also says what the friend wrote.
  if (entry.effectId === 'message' && entry.effectLabel.includes(': ')) event.what += entry.effectLabel.slice(entry.effectLabel.indexOf(': '))
  if (entry.status === 'sent') return { ...event, result: 'wait' }
  if (entry.status === 'executed') return event
  return { ...event, result: 'bad', note: reason(entry.detail, t) }
}

function reason(detail: string, t: Dictionary): string {
  const known = t.journal.reasons
  if (detail === 'Отменено') return known.cancelled
  if (detail.includes('cs2.exe')) return known.noGame
  if (detail.includes('активировать окно')) return known.noFocus
  if (detail.includes('полноэкранном')) return known.fullscreen
  if (detail.includes('администратора')) return known.elevated
  if (detail.includes('Превышено время')) return known.timeout
  if (detail.includes('SendInput')) return known.refused
  return detail
}
