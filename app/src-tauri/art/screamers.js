// Original characters for the starter screamers, drawn with three.js. See render-screamers.mjs.
import * as THREE from 'three'

const W = 640, H = 360, FPS = 25, FRAMES = 75
const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true })
renderer.setSize(W, H)
renderer.shadowMap.enabled = true
renderer.toneMapping = THREE.ACESFilmicToneMapping
const out = document.createElement('canvas')
out.width = W; out.height = H
document.body.append(out)
const ctx = out.getContext('2d', { willReadFrequently: true })

let seed = 1
const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647 }
const lerp = (a, b, k) => a + (b - a) * k
const ease = k => { k = Math.min(1, Math.max(0, k)); return k * k * (3 - 2 * k) }

function noiseTexture(size, dots, light) {
  const c = document.createElement('canvas'); c.width = c.height = size
  const g = c.getContext('2d'); g.fillStyle = '#808080'; g.fillRect(0, 0, size, size)
  for (let i = 0; i < dots; i++) {
    const v = rnd() < light ? 255 : 0
    g.strokeStyle = `rgba(${v},${v},${v},.28)`; g.lineWidth = 1
    const x = rnd() * size, y = rnd() * size
    g.beginPath(); g.moveTo(x, y); g.lineTo(x + rnd() * 6 - 3, y + 4 + rnd() * 9); g.stroke()
  }
  const t = new THREE.CanvasTexture(c); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.repeat.set(3, 2)
  return t
}
const furMap = noiseTexture(512, 26000, .5)
const fur = color => new THREE.MeshStandardMaterial({ color, roughness: 1, bumpMap: furMap, bumpScale: 5, map: noiseTexture(256, 2500, .75) })
const plain = (color, more = {}) => new THREE.MeshStandardMaterial({ color, roughness: .55, ...more })
const metal = () => new THREE.MeshStandardMaterial({ color: 0x8d9299, roughness: .38, metalness: .55 })
const glow = color => new THREE.MeshBasicMaterial({ color })

function ball(mat, r, x, y, z, sx = 1, sy = 1, sz = 1) {
  const m = new THREE.Mesh(new THREE.SphereGeometry(r, 48, 32), mat)
  m.position.set(x, y, z); m.scale.set(sx, sy, sz); m.castShadow = m.receiveShadow = true
  return m
}
function box(mat, w, h, d, x, y, z) {
  const s = new THREE.Shape(), r = Math.min(w, h) * .3
  s.moveTo(-w / 2, h / 2); s.lineTo(w / 2, h / 2); s.lineTo(w / 2, -h / 2 + r)
  s.quadraticCurveTo(w / 2, -h / 2, w / 2 - r, -h / 2); s.lineTo(-w / 2 + r, -h / 2)
  s.quadraticCurveTo(-w / 2, -h / 2, -w / 2, -h / 2 + r)
  const m = new THREE.Mesh(new THREE.ExtrudeGeometry(s, { depth: d, bevelSize: .015, bevelThickness: .015, bevelSegments: 2 }), mat)
  m.position.set(x, y, z); m.castShadow = true
  return m
}
function eye(x, y, z, r, iris, pupil, look = [0, 0]) {
  const g = new THREE.Group(); g.position.set(x, y, z)
  g.add(ball(plain(0xf4efe2, { roughness: .15 }), r, 0, 0, 0))
  const turn = new THREE.Group(); turn.rotation.set(-look[1], look[0], 0); g.add(turn)
  turn.add(ball(glow(iris), r * .56, 0, 0, r * .52, 1, 1, .95))
  turn.add(ball(glow(0x050305), r * pupil, 0, 0, r * .86, 1, 1, .7))
  turn.add(ball(glow(0xffffff), r * .1, r * .2, r * .24, r * 1.03))
  // Red veins make a funny face a little less funny.
  for (let i = 0; i < 14; i++) {
    const a = rnd() * 6.28, pts = []
    for (let j = 0; j < 5; j++) {
      const q = 1.45 - j * .17, b = a + (rnd() - .5) * .22
      pts.push(new THREE.Vector3(Math.sin(q) * Math.cos(b), Math.sin(q) * Math.sin(b), Math.cos(q)).multiplyScalar(r * 1.004))
    }
    g.add(new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), 10, r * .012, 4), glow(0xb32b22)))
  }
  return g
}
function lid(x, y, z, r, mat, tilt, open) {
  const m = new THREE.Mesh(new THREE.SphereGeometry(r * 1.1, 40, 20, 0, Math.PI * 2, 0, Math.PI / 2), mat)
  m.position.set(x, y, z); m.rotation.set(-open, 0, tilt); m.castShadow = true
  return m
}
function teethArc(mat, n, radiusX, radiusZ, w, h, y, up, sharp) {
  const g = new THREE.Group()
  for (let i = 0; i < n; i++) {
    const a = lerp(-1.05, 1.05, n === 1 ? .5 : i / (n - 1))
    const t = sharp
      ? new THREE.Mesh(new THREE.ConeGeometry(w * .55, h * (.8 + rnd() * .5), 10), mat)
      : box(mat, w, h * (.9 + rnd() * .2), .07, 0, 0, 0)
    t.position.set(Math.sin(a) * radiusX, y, Math.cos(a) * radiusZ)
    t.rotation.set(sharp ? (up ? 0 : Math.PI) : up ? Math.PI : 0, sharp ? 0 : a, (rnd() - .5) * .16)
    t.castShadow = true; g.add(t)
  }
  return g
}

/** The same skeleton for every animatronic: a head, a jaw on a hinge and two eyes. */
function beaver() {
  const root = new THREE.Group(), coat = fur(0x7b4a26), light = fur(0xc39a66)
  const ivory = plain(0xf0cf74, { roughness: .3 })
  root.add(ball(coat, 1, 0, 0, 0, 1.12, .98, .95))
  for (const s of [-1, 1]) {
    root.add(ball(coat, .27, s * .93, .62, -.1, 1, 1, .6), ball(light, .17, s * .95, .62, .05, 1, 1, .5))
    root.add(ball(light, .46, s * .34, -.2, .78, 1.05, .8, .85))
    for (let i = 0; i < 6; i++) root.add(ball(glow(0x20140c), .017, s * (.36 + (i % 3) * .1), -.14 - (i > 2 ? .1 : 0), 1.17 - (i % 3) * .035))
  }
  root.add(ball(plain(0x17100e, { roughness: .12 }), .23, 0, .06, 1.13, 1.25, .8, .7))
  root.add(box(ivory, .27, .62, .1, -.145, -.62, 1.02), box(ivory, .27, .62, .1, .145, -.6, 1.02))
  root.add(ball(glow(0x140406), .62, 0, -.5, .28, 1.05, .8, .9))
  const jaw = new THREE.Group(); jaw.position.set(0, -.42, .05)
  const bowl = new THREE.Mesh(new THREE.SphereGeometry(.7, 40, 20, 0, Math.PI * 2, Math.PI / 2, Math.PI / 2), light)
  bowl.scale.set(1, .62, 1.15); bowl.castShadow = true; bowl.material.side = THREE.DoubleSide
  jaw.add(bowl, ball(plain(0x9c2f33, { roughness: .3 }), .4, 0, -.06, .35, .9, .35, 1.1))
  jaw.add(teethArc(plain(0xe3cf9a), 9, .6, .72, .1, .22, .09, true, true))
  for (const s of [-1, 1]) {
    const rod = new THREE.Mesh(new THREE.CylinderGeometry(.05, .05, .6, 12), metal()); rod.position.set(s * .72, .05, .1); jaw.add(rod)
  }
  root.add(jaw)
  root.add(eye(-.4, .3, .76, .29, 0xffa51e, .2), eye(.42, .33, .74, .33, 0xff2f14, .13))
  root.add(lid(-.4, .3, .76, .29, coat, -.28, .1), lid(.42, .33, .74, .33, metal(), .2, .75))
  // The cloth around one eye is gone.
  for (let i = 0; i < 9; i++) { const a = i / 9 * 6.28; root.add(ball(metal(), .036, .42 + Math.cos(a) * .4, .33 + Math.sin(a) * .39, .83 - Math.abs(Math.cos(a)) * .16)) }
  const ring = new THREE.Mesh(new THREE.TorusGeometry(.39, .045, 12, 40), metal()); ring.position.set(.42, .33, .8); ring.rotation.y = .35; root.add(ring)
  const helmet = plain(0xf08a1c, { roughness: .35 }), cap = new THREE.Mesh(new THREE.SphereGeometry(.98, 48, 20, 0, 6.3, 0, Math.PI / 2), helmet)
  cap.position.set(0, .58, -.05); cap.scale.set(1, .74, 1); cap.rotation.z = -.12; cap.castShadow = true
  const brim = new THREE.Mesh(new THREE.CylinderGeometry(1.1, 1.14, .07, 48), helmet); brim.position.set(0, .6, .06); brim.rotation.z = -.12; brim.castShadow = true
  root.add(cap, brim, ball(helmet, .12, .12, 1.18, .12, .9, 1, 4))
  return { root, jaw, open: .95 }
}

function cat() {
  const root = new THREE.Group(), coat = fur(0xd9823b), pale = fur(0xf3dcc0)
  root.add(ball(coat, 1, 0, 0, 0, 1.25, .95, .9))
  for (const s of [-1, 1]) {
    const ear = new THREE.Mesh(new THREE.ConeGeometry(.36, .75, 4), coat); ear.position.set(s * .78, .93, 0); ear.rotation.set(0, .78, -s * .3); ear.castShadow = true
    const inner = new THREE.Mesh(new THREE.ConeGeometry(.22, .5, 4), plain(0xe69a98)); inner.position.set(s * .77, .88, .15); inner.rotation.set(0, .78, -s * .3)
    root.add(ear, inner, ball(pale, .36, s * .27, -.17, .76, 1.1, .75, .7))
    for (let i = 0; i < 3; i++) {
      const w = new THREE.Mesh(new THREE.CylinderGeometry(.007, .012, 1.1, 5), glow(0xf6efe4)); w.position.set(s * 1.0, -.12 - i * .09, .9); w.rotation.z = Math.PI / 2 + s * (i - 1) * .2; root.add(w)
    }
    for (let i = 0; i < 3; i++) root.add(ball(fur(0x8f4a1c), .1, s * (1.05 - i * .03), .28 - i * .2, .5, 1.6, .35, 1))
  }
  for (let i = -1; i < 2; i++) root.add(ball(fur(0x8f4a1c), .09, i * .2, .8, .62, .5, 2.2, 1))
  root.add(ball(plain(0xe0787c, { roughness: .2 }), .1, 0, .02, 1.02, 1.3, .8, .7))
  root.add(ball(glow(0x180508), .66, 0, -.42, .3, 1.2, .78, .86))
  const human = plain(0xf7f1e0, { roughness: .2 })
  root.add(teethArc(human, 10, .62, .68, .125, .2, -.4, false, false))
  const jaw = new THREE.Group(); jaw.position.set(0, -.45, .05)
  const bowl = new THREE.Mesh(new THREE.SphereGeometry(.74, 40, 20, 0, Math.PI * 2, Math.PI / 2, Math.PI / 2), pale)
  bowl.scale.set(1.08, .55, 1.05); bowl.material.side = THREE.DoubleSide; bowl.castShadow = true
  jaw.add(bowl, ball(plain(0xd8565e, { roughness: .25 }), .42, 0, -.02, .36, 1, .35, 1.2), teethArc(human, 10, .64, .7, .12, .19, .1, true, false))
  root.add(jaw)
  // Each eye minds its own business.
  root.add(eye(-.5, .34, .66, .4, 0x9be04a, .3, [-.35, .3]), eye(.5, .36, .66, .43, 0x9be04a, .12, [.3, -.2]))
  return { root, jaw, open: .8 }
}

function form() {
  const c = document.createElement('canvas'); c.width = 900; c.height = 1200
  const g = c.getContext('2d')
  const draw = stamp => {
    g.fillStyle = '#f3eee0'; g.fillRect(0, 0, 900, 1200)
    g.strokeStyle = '#2a2838'; g.lineWidth = 6; g.strokeRect(30, 30, 840, 1140)
    g.fillStyle = '#211f2e'; g.textAlign = 'center'; g.font = '900 82px Rubik,"DejaVu Sans",sans-serif'
    g.fillText('АНКЕТА', 450, 150); g.fillText('НА РАБОТУ', 450, 235)
    g.textAlign = 'left'; g.font = '700 39px Rubik,"DejaVu Sans",sans-serif'
    const rows = ['ФИО: ты', 'Опыт работы: 0 лет', 'Навыки: Mirage, Dust2', 'График: 6/1, с 8:00', 'Вместо каток: смены', 'Зарплата: договоримся']
    rows.forEach((r, i) => { const y = 350 + i * 100; g.fillText(r, 80, y); g.lineWidth = 3; g.beginPath(); g.moveTo(80, y + 18); g.lineTo(820, y + 18); g.stroke() })
    g.lineWidth = 5; g.strokeRect(80, 960, 46, 46); g.fillText('согласен', 145, 998)
    g.strokeStyle = '#b32b22'; g.lineWidth = 9; g.beginPath(); g.moveTo(84, 978); g.lineTo(104, 1002); g.lineTo(142, 944); g.stroke()
    if (stamp) {
      g.save(); g.translate(500, 720); g.rotate(-.24); g.globalAlpha = .93
      g.fillStyle = 'rgba(243,238,224,.8)'; g.fillRect(-370, -125, 740, 235)
      g.lineWidth = 17; g.strokeRect(-370, -125, 740, 235); g.fillStyle = '#b32b22'; g.textAlign = 'center'
      g.font = '900 96px Rubik,"DejaVu Sans",sans-serif'; g.fillText('ТЫ ПРИНЯТ', 0, 8); g.font = '900 48px Rubik,"DejaVu Sans",sans-serif'; g.fillText('выходишь завтра', 0, 76)
      g.restore()
    }
    tex.needsUpdate = true
  }
  const tex = new THREE.CanvasTexture(c); tex.colorSpace = THREE.SRGBColorSpace; tex.anisotropy = 8
  draw(false)
  const root = new THREE.Group()
  const paper = new THREE.Mesh(new THREE.PlaneGeometry(2.1, 2.8, 24, 24), plain(0xffffff, { map: tex, side: THREE.DoubleSide, roughness: .8 }))
  root.add(paper)
  return { root, jaw: null, stampAt: 1.25, draw, paper }
}

const makers = { bobr: beaver, kotik: cat, anketa: form }

window.prepare = name => {
  seed = 4242
  const scene = new THREE.Scene(); scene.background = new THREE.Color(0x05040a); scene.fog = new THREE.Fog(0x05040a, 5, 17)
  const camera = new THREE.PerspectiveCamera(52, W / H, .05, 60)
  const actor = makers[name](); scene.add(actor.root)
  const wall = new THREE.Mesh(new THREE.PlaneGeometry(50, 26), plain(0x2c2740, { roughness: 1, bumpMap: furMap, bumpScale: 8 })); wall.position.z = -11; wall.receiveShadow = true; scene.add(wall)
  const key = new THREE.SpotLight(0xffdcb0, 60, 30, .9, .6, 1.4); key.castShadow = true; key.shadow.mapSize.set(1024, 1024); key.shadow.bias = -.002
  const rim = new THREE.PointLight(0x5b7cff, 24, 20, 1.6), low = new THREE.PointLight(0xff4a30, 7, 12, 1.6)
  scene.add(key, key.target, rim, low, new THREE.AmbientLight(0x6b6a90, .55))
  const state = { scene, camera, actor, key, rim, low, name, last: false }
  window.state = state
}

window.frame = i => {
  const { scene, camera, actor, key, rim, low, name } = window.state
  ctx.globalCompositeOperation = 'source-over'
  const SUB = 4
  for (let s = 0; s < SUB; s++) {
    const t = (i + s / SUB * .7) / FPS
    const paper = name === 'anketa'
    const rush = ease((t - .22) / .2), z = lerp(-9, paper ? 0 : .1, rush * rush)
    const mad = rush * (1 + .5 * Math.sin(t * 5))
    const buzz = f => Math.sin(t * f) * .6 + Math.sin(t * f * 1.73 + 1) * .4
    actor.root.position.set(buzz(61) * .05 * mad, lerp(-.5, paper ? 0 : .02, rush) + buzz(53) * .05 * mad, z)
    actor.root.rotation.set(buzz(37) * .06 * mad + (paper ? 0 : lerp(.35, 0, rush)), buzz(29) * .1 * mad, buzz(43) * .07 * mad + (paper ? (1 - rush) * 6 : (actor.turn ?? 0) * lerp(0, .28, ease((t - .8) / .3))))
    if (actor.jaw) actor.jaw.rotation.x = actor.open * rush * (.72 + .28 * Math.sin(t * 34))
    if (paper) {
      const stamped = t > actor.stampAt
      if (stamped !== window.state.last) { window.state.last = stamped; actor.draw(stamped) }
      const hit = stamped ? Math.exp(-(t - actor.stampAt) * 9) : 0
      actor.root.scale.setScalar(1 + hit * .35)
      const p = actor.paper.geometry.attributes.position
      for (let k = 0; k < p.count; k++) p.setZ(k, Math.sin(p.getY(k) * 2 + t * 20) * .05 + Math.cos(p.getX(k) * 2.4 + t * 13) * .05)
      p.needsUpdate = true; actor.paper.geometry.computeVertexNormals()
    }
    camera.position.set(0, 0, paper ? 2.35 : lerp(3.6, 2.75, ease((t - .4) / 2.4))); camera.rotation.z = buzz(19) * .03 * mad
    const flicker = rush < .05 ? .35 : .85 + .15 * Math.sign(Math.sin(t * 47))
    key.position.set(.9, 2.2, z + 5); key.target.position.copy(actor.root.position); key.intensity = (paper ? 34 : 64) * flicker
    rim.position.set(-2.4, 1, z - 1.2); low.position.set(.5, -2.2, z + 2)
    renderer.render(scene, camera)
    ctx.globalAlpha = 1 / (s + 1); ctx.drawImage(renderer.domElement, 0, 0, W, H)
  }
  ctx.globalAlpha = 1
  const v = ctx.createRadialGradient(W / 2, H / 2, H * .35, W / 2, H / 2, W * .62)
  v.addColorStop(0, 'rgba(0,0,0,0)'); v.addColorStop(1, 'rgba(0,0,0,.72)'); ctx.fillStyle = v; ctx.fillRect(0, 0, W, H)
}
window.ready = true
