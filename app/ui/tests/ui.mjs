// Clicks through the built interface in Chromium with the mock backend.
// Usage: npm run build && npm test
import assert from 'node:assert/strict'
import { existsSync, readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join } from 'node:path'
import { chromium } from 'playwright'

const dist = join(import.meta.dirname, '../dist')
const types = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.woff2': 'font/woff2' }
const server = createServer((request, response) => {
  const path = new URL(request.url, 'http://x').pathname
  const file = join(dist, path === '/' ? 'index.html' : path)
  if (!existsSync(file)) return response.writeHead(404).end()
  response.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file))
})
await new Promise(done => server.listen(0, '127.0.0.1', done))
const url = `http://127.0.0.1:${server.address().port}/`
const browser = await chromium.launch()

async function open(options = {}) {
  const context = await browser.newContext({ viewport: { width: 1040, height: 740 }, locale: 'ru-RU', reducedMotion: 'reduce', permissions: ['clipboard-read', 'clipboard-write'], ...options })
  const page = await context.newPage()
  page.setDefaultTimeout(5000)
  const errors = []
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) errors.push(message.text()) })
  page.on('pageerror', error => errors.push(String(error)))
  await page.goto(url)
  await page.locator('.mock').waitFor()
  return {
    page, errors,
    button: name => page.getByRole('button', { name, exact: true }),
    tab: name => page.getByRole('tab', { name }).click(),
    show: scenario => page.selectOption('.mock', scenario),
    see: text => page.getByText(text).first().waitFor(),
    async done() { assert.deepEqual(errors, []); await context.close() },
  }
}

const tests = {
  async 'consent comes first and can be read in English'() {
    const app = await open()
    await app.show('first_start')
    assert.equal(await app.page.getByRole('tab').count(), 0)
    await app.button('Українська').click()
    await app.see('Спершу домовмося')
    await app.button('English').click()
    await app.see('First, the deal')
    await app.button('Got it, let’s go').click()
    await app.page.getByRole('tab', { name: 'Room' }).waitFor()
    await app.done()
  },
  async 'a room opens, pauses, resumes and closes'() {
    const app = await open()
    await app.show('stopped')
    await app.button('Открыть комнату').click()
    await app.see('Комната открыта')
    await app.button('Пауза').click()
    await app.see('Друзья остались в комнате')
    await app.button('Продолжить').click()
    await app.see('Комната открыта')
    await app.button('Скопировать ссылку').click()
    await app.see('Скопировано')
    await app.button('Стоп всё').click()
    await app.see('Друзья остались в комнате')
    await app.button('Закрыть комнату').click()
    await app.see('Комната закрыта')
    await app.done()
  },
  async 'guests can be muted and let back in'() {
    const app = await open()
    const max = app.page.locator('.people li', { hasText: 'Макс' })
    await max.getByRole('button', { name: 'Пауза 30 с' }).click()
    await max.getByText('Заблокирован ещё').waitFor()
    await max.getByRole('button', { name: 'Снять блокировку' }).click()
    await max.getByRole('button', { name: 'Заблокировать' }).waitFor()
    await app.button('Сменить пароль').click()
    await app.page.getByRole('dialog').waitFor()
    await app.page.keyboard.press('Escape')
    await app.page.getByRole('dialog').waitFor({ state: 'detached' })
    await app.done()
  },
  async 'test builds are offered only after choosing them'() {
    const app = await open()
    await app.tab('Настройки')
    await app.button('Проверить сейчас').click()
    await app.see('У тебя последняя версия')
    await app.page.getByText('Бета', { exact: true }).click()
    await app.page.locator('.notice', { hasText: 'Готова бета 9.1.0-beta.1' }).waitFor()
    await app.page.getByText('Основные', { exact: true }).click()
    await app.page.locator('.notice', { hasText: 'Готова бета' }).waitFor({ state: 'detached' })
    await app.done()
  },
  async 'an effect can be turned off, adjusted and tried'() {
    const app = await open()
    await app.tab('Эффекты')
    await app.page.locator('.key', { hasText: 'Присесть' }).click()
    const pause = app.page.getByRole('textbox', { name: 'Перерыв между нажатиями' })
    await pause.fill('47')
    await pause.press('Enter')
    await app.page.locator('.key', { hasText: 'Раз в 47 с' }).waitFor()
    await app.button('Перерыв между нажатиями: Больше').click()
    await app.page.locator('.key', { hasText: 'Раз в 50 с' }).waitFor()
    const length = app.page.getByRole('textbox', { name: 'Сколько длится' })
    await length.fill('999')
    await length.press('Enter')
    assert.equal(await length.inputValue(), '60')
    await app.page.getByText('Друзья могут нажимать').click()
    await app.page.locator('.key.off', { hasText: 'Присесть' }).waitFor()
    await app.button('Проверить на себе').click()
    await app.page.getByRole('button', { name: /Сработает через/ }).click()
    await app.button('Проверить на себе').waitFor()
    await app.done()
  },
  async 'every step of the grenade has its own time'() {
    const app = await open()
    await app.tab('Эффекты')
    await app.page.locator('.key', { hasText: 'Граната под себя' }).click()
    await app.see('Всего 6,3 с')
    const draw = app.page.getByRole('textbox', { name: 'Достал гранату → смотрит вниз' })
    await draw.fill('1000')
    await draw.press('Enter')
    await app.see('Всего 5,5 с')
    await app.button('Присел → нажимает ПКМ: Больше').click()
    await app.see('Всего 5,5 с')
    const hold = app.page.getByRole('textbox', { name: 'Держать ПКМ', exact: true })
    await hold.fill('9')
    await hold.press('Enter')
    assert.equal(await hold.inputValue(), '20')
    await app.button('Вернуть как было').click()
    await app.see('Всего 6,3 с')
    assert.equal(await draw.inputValue(), '1800')
    await app.done()
  },
  async 'random buy lets the host choose count and items but keeps at least one'() {
    const app = await open()
    await app.tab('Эффекты')
    await app.page.locator('.key', { hasText: 'Случайная закупка' }).click()
    await app.see('Что покупать')
    await app.button('Покупок за раз: Больше').click()
    const count = app.page.getByRole('textbox', { name: 'Покупок за раз' })
    assert.equal(await count.inputValue(), '2')
    const cells = app.page.locator('.buy-grid button')
    assert.equal(await cells.count(), 24)
    const armor = app.button('Броня')
    await armor.click()
    assert.equal(await armor.getAttribute('aria-pressed'), 'false')
    await app.see('Выбрано 23 из 24')
    // Untick everything except the last button; the last one refuses to turn off.
    for (let i = 1; i < 23; i++) await cells.nth(i).click()
    await app.see('Один пункт — его и купит каждый раз')
    const last = cells.nth(23)
    await last.click()
    assert.equal(await last.getAttribute('aria-pressed'), 'true')
    await app.button('Всё').click()
    await app.see('Любой пункт из меню')
    assert.equal(await armor.getAttribute('aria-pressed'), 'true')
    await app.done()
  },
  async 'special buy stands next to random buy and leaves the choice to friends'() {
    const app = await open()
    await app.tab('Эффекты')
    await app.page.locator('.key', { hasText: 'Специальная закупка' }).click()
    await app.see('Друг сам выбирает до 8 предметов')
    assert.equal(await app.page.locator('.buy-grid').count(), 0)
    await app.done()
  },
  async 'settings: shortcut, language and delete question'() {
    const app = await open()
    await app.tab('Настройки')
    await app.button('Изменить').click()
    await app.page.keyboard.press('F9')
    await app.see('Нажми новое сочетание')
    await app.page.keyboard.press('Control+Alt+KeyK')
    await app.page.getByLabel('Ctrl+Alt+K').waitFor()
    await app.button('Удалить').click()
    await app.button('Удалить навсегда').waitFor()
    await app.button('Отмена').click()
    await app.page.getByText('Запускать вместе с Windows').click()
    assert.ok(await app.page.getByRole('switch', { name: /Запускать вместе/ }).isChecked())
    await app.page.getByText('Українська', { exact: true }).click()
    await app.see('Екстрена зупинка')
    assert.equal(await app.page.evaluate(() => document.documentElement.lang), 'uk')
    await app.page.getByText('English', { exact: true }).click()
    await app.see('Emergency stop')
    assert.equal(await app.page.evaluate(() => document.documentElement.lang), 'en')
    await app.done()
  },
  async 'notices and the closing question can be answered'() {
    const app = await open()
    await app.show('hotkey_conflict')
    await app.button('Выбрать другое').click()
    await app.see('занято другой программой')
    await app.tab('Комната')
    await app.show('legacy_migration')
    await app.button('Не переносить').click()
    await app.page.getByText('Нашлась старая версия').waitFor({ state: 'detached' })
    await app.show('closing')
    await app.button('Оставить у часов').click()
    await app.page.getByRole('dialog').waitFor({ state: 'detached' })
    await app.done()
  },
  async 'the beta is installed without leaving the app'() {
    const app = await open()
    await app.tab('Настройки')
    await app.page.getByText('Бета', { exact: true }).click()
    await app.see('Готова бета 9.1.0-beta.1')
    await app.button('Обновить').click()
    await app.see('Скачиваю')
    await app.page.getByRole('progressbar').waitFor()
    // Other pages show the same progress.
    await app.tab('Комната')
    await app.see('Устанавливаю')
    assert.equal(await app.button('Обновить').count(), 0)
    await app.done()
  },
  async 'a failed update can be repeated or done by hand'() {
    const app = await open()
    await app.show('update_failed')
    await app.see('Проверь интернет')
    await app.button('Скачать вручную').waitFor()
    await app.show('update_and_corrupt')
    await app.see('Вышла версия 1.2.0')
    await app.page.locator('.notice.update').getByRole('button', { name: 'Скрыть' }).click()
    assert.equal(await app.page.locator('.notice.update').count(), 0)
    // Hidden above the room, but the settings still offer it.
    await app.tab('Настройки')
    await app.button('Обновить').waitFor()
    await app.show('update_failed')
    await app.button('Попробовать ещё раз').click()
    await app.see('Скачиваю')
    await app.done()
  },
}

// Nothing may stick out of the window or be cut, in any language, down to the smallest size.
for (const [width, height] of [[760, 560], [1040, 740], [1600, 1000]]) for (const locale of ['ru-RU', 'uk-UA', 'en-US']) {
  tests[`everything fits ${width}x${height} ${locale}`] = async () => {
    const app = await open({ viewport: { width, height }, locale })
    const scenarios = await app.page.locator('.mock option').allTextContents()
    const check = async where => {
      const bad = await app.page.evaluate(() => [...document.querySelectorAll('.app *:not(svg *, .mock, .mock *, input)')].filter(e => {
        const box = e.getBoundingClientRect()
        const inline = getComputedStyle(e).display === 'inline'
        return box.width && (box.right > innerWidth + 1 || box.left < -1 || (!inline && e.scrollWidth > e.clientWidth + 1))
      }).map(e => `${e.tagName}.${e.className}: ${e.textContent.slice(0, 40)}`))
      assert.deepEqual(bad, [], where)
    }
    for (const scenario of scenarios) { await app.show(scenario); await app.page.waitForTimeout(60); await check(scenario) }
    await app.show('paused')
    await app.show('online')
    await app.page.getByRole('button', { name: /телефона|телефону|phone/ }).click(); await check('phone'); await app.page.keyboard.press('Escape')
    for (const i of [1, 2, 3]) { await app.page.getByRole('tab').nth(i).click(); await check(`tab ${i}`) }
    await app.page.getByRole('tab').nth(1).click()
    for (const key of await app.page.locator('.key').all()) { await key.click(); await check(await key.innerText()) }
    await app.done()
  }
}

const results = await Promise.allSettled(Object.entries(tests).map(async ([name, test]) => {
  try { await test(); console.log('ok  ', name) } catch (error) { console.error('FAIL', name, '\n', error.message); throw error }
}))
await browser.close()
server.close()
const failed = results.filter(result => result.status === 'rejected').length
console.log(`${results.length - failed}/${results.length} passed`)
process.exitCode = failed ? 1 : 0
