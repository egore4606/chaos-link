// Joins a room exactly like a friend does: invitation link -> website lookup -> Cloudflare Tunnel -> game PC.
// Usage: node scripts/e2e-guest.mjs <invitation link> <accepted|refused> <tunnel URL> <local room>
import assert from 'node:assert/strict'

const invitation = new URL(process.argv[2]), expected = process.argv[3], tunnel = new URL(process.argv[4])
const params = new URLSearchParams(invitation.hash.slice(1)), code = params.get('room')
const direct = { endpoint: `wss://${tunnel.host}/ws`, localRoom: process.argv[5] }
const response = await fetch(new URL('/api/rooms/' + code, invitation), { headers: { 'User-Agent': 'ChaosLink-E2E/1.0' } })
let room = direct
if (response.headers.get('cf-mitigated') === 'challenge') {
  // Cloudflare asks some data centre addresses for a browser check, which a script must not try to pass.
  console.log('::warning::SKIPPED: website lookup (Cloudflare asked this build machine for a browser check); joining through the tunnel directly')
} else {
  assert.equal(response.status, 200, 'the website must know the room')
  room = await response.json()
  assert.equal(room.endpoint, direct.endpoint, 'the website must point to the current tunnel')
  assert.equal(room.localRoom, direct.localRoom)
  console.log('Website lookup returned the current tunnel')
}
const url = new URL(room.endpoint)
url.search = new URLSearchParams({ room: room.localRoom, role: 'controller', name: 'Проверка' })
const socket = new WebSocket(url, { headers: { Origin: invitation.origin } })
const limit = setTimeout(() => { console.error('Timed out'); process.exit(1) }, 30000)
const finish = (ok, text) => { clearTimeout(limit); console.log(text); process.exit(ok ? 0 : 1) }
let sent = false
socket.onopen = () => socket.send(JSON.stringify({ type: 'auth', token: params.get('key') }))
socket.onclose = event => finish(expected === 'refused' && event.code === 1008, `Connection closed: ${event.code} ${event.reason}`)
socket.onmessage = event => {
  const message = JSON.parse(event.data)
  if (message.type === 'triggerRejected') return finish(false, 'Rejected: ' + message.code)
  if (message.type !== 'snapshot') return
  if (expected === 'refused') return finish(false, 'An outdated password was accepted')
  if (!sent && message.agentConnected) { sent = true; socket.send(JSON.stringify({ type: 'trigger', effectId: 'jump' })) }
  const result = message.events.find(item => item.effectId === 'jump' && item.status !== 'sent')
  if (sent && result) finish(result.status === 'executed' && result.detail.startsWith('Выполнено'), `Effect on the PC: ${result.status} (${result.detail})`)
}
