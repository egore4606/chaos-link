// Protocol and security guard tests against the compiled Rust room_server binary.
// Covers the guarantees of scripts/smoke-test.mjs and scripts/room-guard-test.mjs
// adapted to the single-process desktop architecture (no agent role, the host's phone has a
// password of its own, only /health, /.well-known/chaos-link, and /ws exposed).
//
// Usage: node app/scripts/protocol-test.mjs <path-to-room_server-binary>

import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createHash, randomBytes } from 'node:crypto'

const serverBin = process.argv[2]
assert.ok(serverBin, 'Usage: node app/scripts/protocol-test.mjs <room_server binary>')

const room = 'K7M2'
const initialPassword = 'friend-access'
const adminPassword = 'HOST-PHONE-SECRET-42'
const directorySecret = randomBytes(32).toString('hex')
const expectedProof = createHash('sha256')
  .update('chaos-link-proof:' + directorySecret)
  .digest('hex')

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

const proc = spawn(serverBin, [], {
  env: {
    ...process.env,
    CHAOS_TEST_PORT: '0',
    CHAOS_TEST_ROOM: room,
    CHAOS_TEST_PASSWORD: initialPassword,
    CHAOS_TEST_DIRECTORY_URL: 'https://chaos.example',
    CHAOS_TEST_DIRECTORY_SECRET: directorySecret,
    CHAOS_TEST_ADMIN: adminPassword,
  },
  stdio: ['pipe', 'pipe', 'inherit'],
})

let stdoutBuf = ''
const lineWaiters = []
proc.stdout.setEncoding('utf8')
proc.stdout.on('data', chunk => {
  stdoutBuf += chunk
  let nl
  while ((nl = stdoutBuf.indexOf('\n')) !== -1) {
    const line = stdoutBuf.slice(0, nl).trim()
    stdoutBuf = stdoutBuf.slice(nl + 1)
    for (let i = lineWaiters.length - 1; i >= 0; i--) {
      if (lineWaiters[i].pred(line)) {
        const w = lineWaiters.splice(i, 1)[0]
        w.resolve(line)
      }
    }
  }
})

function waitForLine(pred, timeout = 10000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('Timed out waiting for server line')), timeout)
    lineWaiters.push({
      pred,
      resolve: line => {
        clearTimeout(timer)
        resolve(line)
      },
    })
  })
}

async function sendControl(obj) {
  const done = waitForLine(line => line.startsWith('OK '))
  proc.stdin.write(JSON.stringify(obj) + '\n')
  return done
}

async function until(check, what, timeout = 6000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    const val = check()
    if (val) return val
    await sleep(20)
  }
  throw new Error('Timed out: ' + what)
}

try {
  const readyLine = await waitForLine(line => line.startsWith('READY '))
  const port = readyLine.slice('READY '.length).trim()
  const baseHttp = `http://127.0.0.1:${port}`

  function connect({ token, role = 'controller', name = 'Гость', ip, origin }) {
    const headers = {
      ...(ip && { 'CF-Connecting-IP': ip }),
      ...(origin && { Origin: origin }),
    }
    const socket = new WebSocket(
      `ws://127.0.0.1:${port}/ws?room=${room}&role=${role}&name=${encodeURIComponent(name)}`,
      { headers },
    )
    const client = { socket, messages: [], closed: null }
    socket.onopen = () => socket.send(JSON.stringify({ type: 'auth', token }))
    socket.onmessage = event => client.messages.push(JSON.parse(event.data))
    socket.onerror = () => {
      client.closed ??= { code: 0, reason: '' }
    }
    socket.onclose = event => {
      client.closed = { code: event.code, reason: event.reason }
    }
    client.send = message => socket.send(JSON.stringify(message))
    return client
  }

  const joined = c => until(() => c.messages.some(m => m.type === 'snapshot'), 'joining room')
  const refused = c => until(() => c.closed, 'refusal')
  const lastSnap = c => c.messages.findLast(m => m.type === 'snapshot')

  // 1. Only /health, /.well-known/chaos-link, and /ws are exposed.
  const healthRes = await fetch(`${baseHttp}/health`)
  assert.equal(healthRes.status, 200)
  const health = await healthRes.json()
  assert.equal(health.status, 'ok')
  assert.equal(health.room, room)
  assert.equal(health.agentConnected, true)

  const wkRes = await fetch(`${baseHttp}/.well-known/chaos-link`)
  assert.equal(wkRes.status, 200)
  const wk = await wkRes.json()
  assert.equal(wk.app, 'chaos-link')
  assert.equal(wk.protocol, 1)
  assert.equal(wk.room, room)
  assert.equal(wk.proof, expectedProof)

  assert.equal((await fetch(`${baseHttp}/`)).status, 404)
  assert.equal((await fetch(`${baseHttp}/api/health`)).status, 404)
  assert.equal((await fetch(`${baseHttp}/index.html`)).status, 404)

  // 2. Origin checks.
  const evil = connect({ token: initialPassword, origin: 'https://evil.example' })
  assert.notEqual((await refused(evil)).code, 1000)

  const sameHost = connect({
    token: initialPassword,
    origin: `http://127.0.0.1:${port}`,
    ip: '10.1.0.1',
  })
  await joined(sameHost)

  const siteOrigin = connect({
    token: initialPassword,
    origin: 'https://chaos.example',
    ip: '10.1.0.2',
  })
  await joined(siteOrigin)

  // 3. The host's role has its own password, and the agent role does not exist.
  assert.equal(
    (await refused(connect({ token: initialPassword, role: 'admin', ip: '10.1.0.9' }))).reason,
    'Invalid credentials',
  )
  assert.equal(
    (await refused(connect({ token: initialPassword, role: 'agent', ip: '10.1.0.9' }))).reason,
    'Invalid credentials',
  )

  // 4. Lockout after 10 failures from one IP; another IP still succeeds.
  for (let i = 0; i < 10; i++) {
    assert.equal(
      (await refused(connect({ token: 'wrong', ip: '10.2.0.1' }))).reason,
      'Invalid credentials',
    )
  }
  assert.equal(
    (await refused(connect({ token: initialPassword, ip: '10.2.0.1' }))).reason,
    'Too many attempts',
  )
  const otherIp = connect({ token: initialPassword, ip: '10.2.0.2' })
  await joined(otherIp)

  // 5. Controller cannot invoke admin commands over WebSocket.
  sameHost.send({ type: 'pause', paused: true })
  await until(
    () => sameHost.messages.some(m => m.type === 'error' && m.code === 'admin_required'),
    'admin_required on pause',
  )

  // 6. Shared cooldown & atomic simultaneous trigger race.
  const first = connect({ token: initialPassword, name: 'Егор', ip: '10.3.0.1' })
  const second = connect({ token: initialPassword, name: 'Макс', ip: '10.3.0.2' })
  await joined(first)
  await joined(second)

  first.send({ type: 'trigger', effectId: 'reload' })
  await until(
    () =>
      lastSnap(first)?.effects.some(e => e.id === 'reload' && e.nextAvailableAt > Date.now()) &&
      lastSnap(second)?.effects.some(e => e.id === 'reload' && e.nextAvailableAt > Date.now()),
    'shared reload cooldown',
  )
  const cd1 = lastSnap(first).effects.find(e => e.id === 'reload').nextAvailableAt
  const cd2 = lastSnap(second).effects.find(e => e.id === 'reload').nextAvailableAt
  assert.equal(cd1, cd2, 'both guests must see the exact same cooldown timestamp')

  second.send({ type: 'trigger', effectId: 'reload' })
  const cdReject = await until(
    () => second.messages.find(m => m.type === 'triggerRejected' && m.effectId === 'reload'),
    'cooldown rejection',
  )
  assert.equal(cdReject.code, 'cooldown')

  // Execution result completes with Выполнено
  await until(
    () =>
      lastSnap(first)?.events.some(
        e => e.effectId === 'reload' && e.status === 'executed' && e.detail.startsWith('Выполнено'),
      ),
    'reload execution completion',
  )

  // Simultaneous race on jump: exactly one accepted, one rejected.
  first.send({ type: 'trigger', effectId: 'jump' })
  second.send({ type: 'trigger', effectId: 'jump' })
  await until(
    () =>
      [...first.messages, ...second.messages].some(
        m => m.type === 'triggerRejected' && m.effectId === 'jump',
      ),
    'race rejection',
  )
  await sleep(100)
  const jumpTriggers = first.messages.filter(
    m => m.type === 'effectTriggered' && m.effectId === 'jump',
  )
  const jumpRejections = [...first.messages, ...second.messages].filter(
    m => m.type === 'triggerRejected' && m.effectId === 'jump',
  )
  assert.equal(jumpTriggers.length, 1, 'race must trigger exactly once')
  assert.equal(jumpRejections.length, 1, 'race must reject exactly one guest')

  // 7. Host pause/resume and disabling an effect.
  await sendControl({ cmd: 'pause', paused: true })
  await until(() => lastSnap(first)?.paused === true, 'paused snapshot')
  first.send({ type: 'trigger', effectId: 'drop_weapon' })
  await until(
    () =>
      first.messages.some(
        m => m.type === 'triggerRejected' && m.effectId === 'drop_weapon' && m.code === 'paused',
      ),
    'paused rejection',
  )
  await sendControl({ cmd: 'pause', paused: false })
  await until(() => lastSnap(first)?.paused === false, 'resumed snapshot')

  await sendControl({
    cmd: 'setEffect',
    effectId: 'screamer',
    enabled: false,
    cooldownSeconds: 90,
    durationSeconds: 3,
  })
  await until(
    () => !lastSnap(first)?.effects.some(e => e.id === 'screamer'),
    'disabled effect hidden from snapshot',
  )
  first.send({ type: 'trigger', effectId: 'screamer' })
  await until(
    () =>
      first.messages.some(
        m =>
          m.type === 'triggerRejected' &&
          m.effectId === 'screamer' &&
          m.code === 'effect_disabled',
      ),
    'disabled effect rejected',
  )

  // 8. IPv6 /64 blocking across reconnect with different nickname.
  const pest = connect({ token: initialPassword, name: 'Вредина', ip: '2001:db8:1:2::5' })
  await joined(pest)
  const pestId = await until(
    () => lastSnap(pest)?.controllers.find(c => c.name === 'Вредина')?.id,
    'pest id',
  )
  await sendControl({ cmd: 'blockGuest', guestId: pestId, seconds: -1 })
  await until(
    () => lastSnap(pest)?.controllers.find(c => c.id === pestId)?.blockedPermanently === true,
    'permanent block',
  )
  pest.socket.close()

  const pestAgain = connect({
    token: initialPassword,
    name: 'Другой ник',
    ip: '2001:db8:1:2::99',
  })
  await joined(pestAgain)
  pestAgain.send({ type: 'trigger', effectId: 'drop_weapon' })
  await until(
    () =>
      pestAgain.messages.some(
        m => m.type === 'triggerRejected' && m.code === 'user_blocked',
      ),
    'ipv6 /64 block persists across nickname change',
  )

  // 9. Flood protection (too_fast) and 16 KB message size limit.
  const spammer = connect({ token: initialPassword, name: 'Спамер', ip: '10.3.0.9' })
  await joined(spammer)
  for (let i = 0; i < 60; i++) spammer.send({ type: 'ping', clientTime: 1 })
  await until(
    () => spammer.messages.some(m => m.type === 'error' && m.code === 'too_fast'),
    'flood protection too_fast',
  )

  const big = connect({ token: initialPassword, name: 'Big', ip: '10.3.0.10' })
  await joined(big)
  big.socket.send('x'.repeat(40000))
  await refused(big)

  // 10. The host's phone.
  const host = connect({ token: adminPassword, role: 'admin', name: 'кто угодно', ip: '10.5.0.1' })
  await joined(host)
  const guest = connect({ token: initialPassword, name: 'Гость 5', ip: '10.5.0.2' })
  await joined(guest)
  assert.equal(lastSnap(host).admin.effects.length, 17)
  assert.equal(lastSnap(host).controllers.find(c => c.role === 'admin').name, 'Хозяин')
  assert.equal(lastSnap(guest).admin, undefined)

  guest.send({ type: 'admin', action: 'pause', paused: true })
  await until(
    () => guest.messages.some(m => m.type === 'error' && m.code === 'admin_required'),
    'admin_required for a guest',
  )
  host.send({ type: 'admin', action: 'pause', paused: true })
  await until(() => lastSnap(guest)?.paused === true, 'pause from the phone')
  host.send({ type: 'admin', action: 'pause', paused: false })
  await until(() => lastSnap(guest)?.paused === false, 'resume from the phone')

  host.send({ type: 'admin', action: 'effect', effectId: 'roach', enabled: false })
  await until(() => !lastSnap(guest).effects.some(e => e.id === 'roach'), 'roach switched off')
  assert.equal(lastSnap(host).admin.effects.find(e => e.id === 'roach').enabled, false)

  const guestId = lastSnap(host).controllers.find(c => c.name === 'Гость 5').id
  host.send({ type: 'admin', action: 'block', userId: guestId, seconds: 60 })
  const block = await until(
    () => lastSnap(host).admin.blocks.find(b => b.name === 'Гость 5'),
    'block from the phone',
  )
  host.send({ type: 'admin', action: 'unblock', blockId: block.id })
  await until(() => !lastSnap(host).admin.blocks.some(b => b.id === block.id), 'unblock')

  // 11. A message carries text.
  guest.send({ type: 'trigger', effectId: 'message' })
  await until(
    () => guest.messages.some(m => m.type === 'triggerRejected' && m.code === 'text_required'),
    'message without text',
  )
  guest.send({ type: 'trigger', effectId: 'message', text: ' Сзади!\n ' })
  await until(
    () =>
      lastSnap(host).events.some(
        e => e.effectLabel === 'Послание: Сзади!' && e.status === 'executed',
      ),
    'message with text',
    12000,
  )

  // 12. Live guest password change disconnects existing guests with "Password changed".
  await sendControl({ cmd: 'changePassword', password: 'NEWPASS2' })
  assert.equal((await refused(first)).reason, 'Password changed')
  assert.equal((await refused(guest)).reason, 'Password changed')
  assert.equal(host.closed, null, 'the phone of the host stays connected')
  assert.equal(
    (await refused(connect({ token: initialPassword, ip: '10.4.0.1' }))).reason,
    'Invalid credentials',
  )
  const fresh = connect({ token: 'NEWPASS2', ip: '10.4.0.1' })
  await joined(fresh)
  fresh.socket.close()

  for (const c of [host, sameHost, siteOrigin, otherIp, second, pestAgain, spammer]) {
    try {
      c.socket.close()
    } catch {}
  }

  await sendControl({ cmd: 'shutdown' })
  console.log(
    "Rust room server protocol test passed: endpoints, origins, lockout, host's phone, message text, shared cooldown, race, pause, disabled effects, IPv6 /64 block, flood, 16KB limit, and live password change.",
  )
} finally {
  try {
    proc.kill()
  } catch {}
}
