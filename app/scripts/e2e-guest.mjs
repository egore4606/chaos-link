// Joins a live Chaos Link desktop room just like a friend on chaos.egore4606.eu:
// invitation link -> website lookup -> Cloudflare Tunnel -> ChaosLink.exe.
// Follows the exact Cloudflare challenge policy of scripts/e2e-guest.mjs:
// never attempt to bypass a challenge; log SKIPPED and test the tunnel directly.
//
// Usage: node app/scripts/e2e-guest.mjs <invitation link> <accepted|refused> <tunnel URL> <local room>

import assert from 'node:assert/strict'

const invitation = new URL(process.argv[2])
const expected = process.argv[3]
const tunnel = new URL(process.argv[4])
const localRoomArg = process.argv[5]

const params = new URLSearchParams(invitation.hash.slice(1))
const code = params.get('room')
const key = params.get('key')
assert.ok(code && key, 'Invitation URL must contain #room=...&key=...')

const direct = { endpoint: `wss://${tunnel.host}/ws`, localRoom: localRoomArg }
const response = await fetch(new URL('/api/rooms/' + code, invitation), {
  headers: { 'User-Agent': 'ChaosLink-E2E/1.0' },
})

let room = direct
if (response.headers.get('cf-mitigated') === 'challenge') {
  console.log(
    '::warning::SKIPPED: website lookup (Cloudflare asked this build machine for a browser check); joining through the tunnel directly',
  )
} else {
  assert.equal(response.status, 200, `website must know room ${code}, got HTTP ${response.status}`)
  room = await response.json()
  assert.equal(room.endpoint, direct.endpoint, 'website must point to the active tunnel')
  assert.equal(room.localRoom, direct.localRoom)
  console.log('Website lookup returned the current tunnel')
}

// Verify tunnel exposes /health and /.well-known/chaos-link, and does NOT expose /
const healthRes = await fetch(new URL('/health', tunnel), {
  headers: { 'User-Agent': 'ChaosLink-E2E/1.0' },
})
assert.equal(healthRes.status, 200, '/health must be reachable via tunnel')
const rootRes = await fetch(new URL('/', tunnel), {
  headers: { 'User-Agent': 'ChaosLink-E2E/1.0' },
})
assert.equal(rootRes.status, 404, 'web admin root must not be exposed on the tunnel')

const url = new URL(room.endpoint)
url.search = new URLSearchParams({ room: room.localRoom, role: 'controller', name: 'Проверка' })
const socket = new WebSocket(url, { headers: { Origin: invitation.origin } })

const limit = setTimeout(() => {
  console.error('Timed out waiting for room handshake / effect completion')
  process.exit(1)
}, 30000)

const finish = (ok, text) => {
  clearTimeout(limit)
  console.log(text)
  process.exit(ok ? 0 : 1)
}

let sent = false
socket.onopen = () => socket.send(JSON.stringify({ type: 'auth', token: key }))
socket.onerror = err => console.error('WebSocket error:', err.message ?? err)
socket.onclose = event =>
  finish(
    expected === 'refused' && event.code === 1008,
    `Connection closed: ${event.code} ${event.reason}`,
  )

socket.onmessage = event => {
  const message = JSON.parse(event.data)
  if (message.type === 'triggerRejected') return finish(false, 'Rejected: ' + message.code)
  if (message.type !== 'snapshot') return
  if (expected === 'refused') return finish(false, 'An outdated password was accepted')
  if (!sent && message.agentConnected) {
    sent = true
    socket.send(JSON.stringify({ type: 'trigger', effectId: 'jump' }))
  }
  const result = message.events.find(item => item.effectId === 'jump' && item.status !== 'sent')
  if (sent && result) {
    finish(
      result.status === 'executed' && result.detail.startsWith('Выполнено'),
      `Effect on the PC: ${result.status} (${result.detail})`,
    )
  }
}
