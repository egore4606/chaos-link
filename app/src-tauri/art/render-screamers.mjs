// Draws the starter screamers as PNG frames: node render-screamers.mjs <folder with three> <output folder> [name...]
import { createServer } from 'node:http'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const { chromium } = createRequire(new URL('../../ui/package.json', import.meta.url))('playwright')
const [three, target, ...only] = process.argv.slice(2)
const page = `<!doctype html><script type="importmap">{"imports":{"three":"/three/three.module.js"}}</script><body><script type="module" src="/s.js"></script>`
const server = createServer((req, res) => {
  const js = body => res.writeHead(200, { 'content-type': 'text/javascript' }).end(body)
  if (req.url === '/s.js') return js(readFileSync(new URL('screamers.js', import.meta.url)))
  const lib = /^\/three\/(three\.[a-z.]+js)$/.exec(req.url)
  if (lib) return js(readFileSync(`${three}/build/${lib[1]}`))
  res.writeHead(200, { 'content-type': 'text/html' }).end(page)
}).listen(0, '127.0.0.1')
await new Promise(r => server.once('listening', r))
const browser = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const step = Number(process.env.STEP ?? 1)
await Promise.all((only.length ? only : ['bobr', 'kotik', 'anketa']).map(async name => {
  const tab = await browser.newPage()
  tab.on('pageerror', e => console.error(name, e.message)); tab.on('console', m => m.type() === 'error' && console.error(name, m.text()))
  await tab.goto(`http://127.0.0.1:${server.address().port}/`)
  await tab.waitForFunction(() => window.ready)
  await tab.evaluate(n => window.prepare(n), name)
  mkdirSync(`${target}/${name}`, { recursive: true })
  for (let i = 0; i < 75; i += step) {
    const file = `${target}/${name}/${String(i).padStart(3, '0')}.png`
    if (existsSync(file)) continue
    const data = await tab.evaluate(n => { window.frame(n); return document.querySelector('body > canvas').toDataURL('image/png') }, i)
    writeFileSync(file, Buffer.from(data.split(',')[1], 'base64'))
  }
}))
await browser.close(); server.close()
