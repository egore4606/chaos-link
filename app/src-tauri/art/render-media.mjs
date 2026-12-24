// Draws the pictures in ../media from the SVG files here: node src-tauri/art/render-media.mjs
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const { chromium } = createRequire(new URL('../../ui/package.json', import.meta.url))('playwright')
const here = new URL('.', import.meta.url)
const browser = await chromium.launch()

async function draw(file, width, height, out, transparent, change, arg) {
  const page = await browser.newPage({ viewport: { width, height } })
  await page.setContent(`<style>body{margin:0;background:transparent}svg{display:block;width:100vw;height:100vh}</style>${readFileSync(new URL(file, here), 'utf8')}`)
  await page.evaluate(change, arg)
  await page.screenshot({ path: new URL(`../media/${out}`, here).pathname, omitBackground: transparent })
  await page.close()
}

const ad = (c) => {
  const root = document.querySelector('svg')
  for (const [k, v] of Object.entries(c.vars)) root.style.setProperty(k, v)
  document.querySelector('#fish').setAttribute('transform', `translate(5 -128) rotate(${c.fish})`)
  document.querySelector('#rays').innerHTML = Array.from({ length: 16 }, (_, i) =>
    `<path transform="rotate(${i * 22.5 + c.turn} 640 380)" d="M640 380L1540 290V470Z"/>`).join('')
}
await draw('ad.svg', 1280, 720, 'ad-a.png', false, ad, { turn: 0, fish: -14, vars: { '--in': '#ff5fa2', '--out': '#7a1fd1', '--ray': '#ff9d2e' } })
await draw('ad.svg', 1280, 720, 'ad-b.png', false, ad, { turn: 11.25, fish: 14, vars: { '--in': '#4fd8ff', '--out': '#1b3fd6', '--ray': '#8affc1' } })

const roach = (s) => {
  // Three legs a side; opposite legs move together, as on a real one.
  const legs = [[170, -46, 84], [235, 0, 96], [305, 44, 78]]
  let d = ''
  legs.forEach(([x, lean, len], i) => {
    for (const side of [-1, 1]) {
      const sway = (i % 2 === 0 ? 1 : -1) * side * s * 20
      const y = 256 + side * 56
      d += `<path d="M${x} ${y}l${lean * 0.5 + sway} ${side * len * 0.5}l${lean + sway} ${side * len * 0.65}"/>`
    }
  })
  document.querySelector('#legs').innerHTML = d
  document.querySelector('#f1').setAttribute('d', `M400 240Q440 ${180 + s * 14} 496 ${150 + s * 22}`)
  document.querySelector('#f2').setAttribute('d', `M400 272Q440 ${332 + s * 14} 496 ${362 + s * 22}`)
}
await draw('roach.svg', 512, 512, 'roach-a.png', true, roach, 1)
await draw('roach.svg', 512, 512, 'roach-b.png', true, roach, -1)
await browser.close()
