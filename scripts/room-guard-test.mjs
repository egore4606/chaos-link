// Verifies the public side of the room server: origins, password guessing, blocks and password changes.
// Usage: node scripts/room-guard-test.mjs <port> <appsettings.Production.json used by that server>
import assert from 'node:assert/strict'
import { readFile, rename, writeFile } from 'node:fs/promises'

const [port = '5075', settingsPath] = process.argv.slice(2)
const room = 'K7M2', sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
function connect({ token, role = 'controller', name = 'Гость', ip, origin }) {
  const headers = { ...(ip && { 'CF-Connecting-IP': ip }), ...(origin && { Origin: origin }) }
  const socket = new WebSocket(`ws://127.0.0.1:${port}/ws?room=${room}&role=${role}&name=${encodeURIComponent(name)}`, { headers })
  const client = { socket, messages: [], closed: null }
  socket.onopen = () => socket.send(JSON.stringify({ type: 'auth', token }))
  socket.onmessage = event => client.messages.push(JSON.parse(event.data))
  socket.onerror = () => { client.closed ??= { code: 0 } }
  socket.onclose = event => { client.closed = { code: event.code, reason: event.reason } }
  client.send = message => socket.send(JSON.stringify(message))
  return client
}
async function until(check, what, timeout = 6000) {
  const end = Date.now() + timeout
  while (Date.now() < end) { const value = check(); if (value) return value; await sleep(20) }
  throw new Error('Timed out: ' + what)
}
const joined = client => until(() => client.messages.some(m => m.type === 'snapshot'), 'joining the room')
const refused = client => until(() => client.closed, 'refusal')
const last = client => client.messages.findLast(m => m.type === 'snapshot')

const proof = await (await fetch(`http://127.0.0.1:${port}/.well-known/chaos-link`)).json()
assert.equal(proof.app, 'chaos-link'); assert.equal(proof.room, room); assert.match(proof.proof, /^[a-f0-9]{64}$/)

assert.equal((await refused(connect({ token: 'friend-access', origin: 'https://evil.example' }))).code !== 1000, true)
await joined(connect({ token: 'friend-access', origin: `http://127.0.0.1:${port}`, ip: '10.1.0.1' }))
await joined(connect({ token: 'friend-access', origin: 'https://chaos.example', ip: '10.1.0.2' }))

for (let i = 0; i < 10; i++) assert.equal((await refused(connect({ token: 'wrong', ip: '10.2.0.1' }))).reason, 'Invalid credentials')
assert.equal((await refused(connect({ token: 'friend-access', ip: '10.2.0.1' }))).reason, 'Too many attempts')
await joined(connect({ token: 'friend-access', ip: '10.2.0.2' }))

const agent = connect({ token: 'agent-secret', role: 'agent', name: 'ПК' }), admin = connect({ token: 'admin-access', role: 'admin', name: 'Хозяин' })
const pest = connect({ token: 'friend-access', name: 'Вредина', ip: '2001:db8:1:2::5' })
for (const client of [agent, admin, pest]) await joined(client)
const id = await until(() => last(admin).controllers.find(c => c.name === 'Вредина')?.id, 'guest list')
admin.send({ type: 'blockUser', targetClientId: id, blockSeconds: -1 })
await until(() => last(pest).controllers.find(c => c.id === id)?.blockedPermanently, 'block')
pest.socket.close()
const again = connect({ token: 'friend-access', name: 'Другой ник', ip: '2001:db8:1:2::99' }); await joined(again)
again.send({ type: 'trigger', effectId: 'jump' })
assert.equal((await until(() => again.messages.find(m => m.type === 'triggerRejected'), 'rejection')).code, 'user_blocked')
const friend = connect({ token: 'friend-access', name: 'Друг', ip: '10.3.0.1' }); await joined(friend)
friend.send({ type: 'trigger', effectId: 'jump' })
await until(() => agent.messages.some(m => m.type === 'command' && m.effectId === 'jump'), 'command for the agent')

const spammer = connect({ token: 'friend-access', name: 'Спамер', ip: '10.3.0.2' }); await joined(spammer)
for (let i = 0; i < 60; i++) spammer.send({ type: 'ping', clientTime: 1 })
await until(() => spammer.messages.some(m => m.code === 'too_fast'), 'flood protection')
const big = connect({ token: 'friend-access', ip: '10.3.0.3' }); await joined(big)
big.socket.send('x'.repeat(40000)); await refused(big)

if (settingsPath) {
  const settings = JSON.parse((await readFile(settingsPath, 'utf8')).replace(/^\uFEFF/, ''))
  settings.ChaosLink.ControllerToken = 'NEWPASS2'
  await writeFile(settingsPath + '.new', JSON.stringify(settings)); await rename(settingsPath + '.new', settingsPath)
  assert.equal((await refused(friend)).reason, 'Password changed')
  assert.equal((await refused(connect({ token: 'friend-access', ip: '10.4.0.1' }))).reason, 'Invalid credentials')
  await joined(connect({ token: 'NEWPASS2', ip: '10.4.0.1' }))
  assert.equal(admin.closed, null); assert.equal(agent.closed, null)
}
console.log('Room guard test passed: origins, lockout, address blocks, flood and size limits' + (settingsPath ? ', live password change' : ''))
process.exit(0)
