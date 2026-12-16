import type { IcsTime } from '../types'

// Zones Windows fréquentes (Outlook / Exchange) → IANA.
const WINDOWS_ZONES: Record<string, string> = {
  'Romance Standard Time': 'Europe/Paris',
  'W. Europe Standard Time': 'Europe/Berlin',
  'Central Europe Standard Time': 'Europe/Budapest',
  'Central European Standard Time': 'Europe/Warsaw',
  'GMT Standard Time': 'Europe/London',
  'Greenwich Standard Time': 'Atlantic/Reykjavik',
  'UTC': 'UTC',
  'Eastern Standard Time': 'America/New_York',
  'Central Standard Time': 'America/Chicago',
  'Mountain Standard Time': 'America/Denver',
  'Pacific Standard Time': 'America/Los_Angeles',
  'Tokyo Standard Time': 'Asia/Tokyo',
  'China Standard Time': 'Asia/Shanghai',
  'India Standard Time': 'Asia/Kolkata',
}

function isKnownZone(zone: string): boolean {
  try {
    new Intl.DateTimeFormat('en', { timeZone: zone })
    return true
  } catch {
    return false
  }
}

/** Offset (ms) of `zone` at instant `date`: wall time there minus UTC. */
function zoneOffset(date: Date, zone: string): number {
  const parts = Object.fromEntries(
    new Intl.DateTimeFormat('en-US', {
      timeZone: zone, hourCycle: 'h23',
      year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit',
    }).formatToParts(date).map(p => [p.type, p.value]),
  )
  const asUtc = Date.UTC(+parts.year, +parts.month - 1, +parts.day, +parts.hour, +parts.minute, +parts.second)
  return asUtc - date.getTime()
}

export interface ResolvedTime {
  date: Date
  allDay: boolean
  /** Zone shown when it could not be converted to local time. */
  unresolvedZone: string | null
}

/** Instant of an iCalendar time: UTC, wall time in a zone, or floating (local). */
export function resolveIcsTime(t: IcsTime): ResolvedTime {
  const [d, time = '00:00:00'] = t.local.split('T')
  const [y, mo, da] = d.split('-').map(Number)
  const [h, mi, s] = time.split(':').map(Number)
  if (t.allDay) return { date: new Date(y, mo - 1, da), allDay: true, unresolvedZone: null }
  const wallAsUtc = Date.UTC(y, mo - 1, da, h, mi, s)
  if (t.utc) return { date: new Date(wallAsUtc), allDay: false, unresolvedZone: null }
  if (!t.tzid) return { date: new Date(y, mo - 1, da, h, mi, s), allDay: false, unresolvedZone: null }
  const zone = WINDOWS_ZONES[t.tzid] ?? t.tzid
  if (!isKnownZone(zone)) {
    return { date: new Date(y, mo - 1, da, h, mi, s), allDay: false, unresolvedZone: t.tzid }
  }
  // Two passes handle instants next to a daylight-saving change.
  let instant = wallAsUtc - zoneOffset(new Date(wallAsUtc), zone)
  instant = wallAsUtc - zoneOffset(new Date(instant), zone)
  return { date: new Date(instant), allDay: false, unresolvedZone: null }
}

const dayFmt = new Intl.DateTimeFormat('fr-FR', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })
const timeFmt = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' })

/** « jeudi 18 décembre 2026, 16:00 – 16:45 », in the user's local time. */
export function formatIcsRange(start: IcsTime | null, end: IcsTime | null): string {
  if (!start) return ''
  const s = resolveIcsTime(start)
  const zone = s.unresolvedZone ? ` (${s.unresolvedZone})` : ''
  if (s.allDay) {
    if (!end) return dayFmt.format(s.date)
    // DTEND of an all-day event is exclusive.
    const last = resolveIcsTime(end).date
    last.setDate(last.getDate() - 1)
    return last.getTime() > s.date.getTime()
      ? `${dayFmt.format(s.date)} → ${dayFmt.format(last)}`
      : dayFmt.format(s.date)
  }
  if (!end) return `${dayFmt.format(s.date)}, ${timeFmt.format(s.date)}${zone}`
  const e = resolveIcsTime(end)
  const sameDay = s.date.toDateString() === e.date.toDateString()
  return sameDay
    ? `${dayFmt.format(s.date)}, ${timeFmt.format(s.date)} – ${timeFmt.format(e.date)}${zone}`
    : `${dayFmt.format(s.date)}, ${timeFmt.format(s.date)} → ${dayFmt.format(e.date)}, ${timeFmt.format(e.date)}${zone}`
}
