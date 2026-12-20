// A dedicated Chromium process. Control stays on inherited pipes. Only the
// host chooses the page, profile, selectors and permitted resource origins.
import { spawn } from 'node:child_process'
import { setTimeout as pause } from 'node:timers/promises'
import { readFileSync } from 'node:fs'
import { StringDecoder } from 'node:string_decoder'

const { chrome, profile, page } = JSON.parse(readFileSync(0, 'utf8'))
const url = new URL(page.url)
const origins = new Set([url.origin, ...(page.resources ?? [])])
const child = spawn(chrome, [
  '--headless', '--remote-debugging-pipe', '--user-data-dir=' + profile,
  '--disable-background-networking', '--disable-sync', '--disable-extensions',
  '--disable-default-apps', '--disable-component-update', '--disable-quic',
  '--no-first-run', '--no-default-browser-check', 'about:blank',
], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] })
let next = 0, sessionId, count = 0, bytes = 0, denied = false
const awaiting = new Map()
const until = setTimeout(() => { child.kill('SIGKILL'); process.exit(1) }, 24000)
child.on('exit', () => {
  clearTimeout(until)
  for (const waiter of awaiting.values()) waiter.reject(new Error('Browser closed'))
})

function send(method, params = {}) {
  const id = ++next
  const result = new Promise((resolve, reject) => awaiting.set(id, { resolve, reject }))
  child.stdio[3].write(JSON.stringify({ id, method, params, sessionId }) + '\0')
  return result
}

function receive({ id, result, error, method, params }) {
  if (id) {
    const waiter = awaiting.get(id)
    awaiting.delete(id)
    if (error) waiter?.reject(new Error('Browser command failed'))
    else waiter?.resolve(result)
  } else if (method === 'Fetch.requestPaused') {
    const { requestId, request, resourceType } = params
    const target = new URL(request.url)
    const document = resourceType === 'Document'
    if (count >= 160) denied = true
    const allowed = !denied && request.method === 'GET' && (document
      ? target.href === url.href && !params.redirectedRequestId
      : origins.has(target.origin) && ['Script', 'Stylesheet', 'XHR', 'Fetch'].includes(resourceType))
    if (document && !allowed) denied = true
    if (allowed) count++
    send(allowed ? 'Fetch.continueRequest' : 'Fetch.failRequest',
      allowed ? { requestId } : { requestId, errorReason: 'BlockedByClient' }).catch(() => {})
  } else if (method === 'Network.loadingFinished') {
    bytes += params.encodedDataLength
    if (bytes > 16000000) denied = true
  }
}

let pending = ''
const decoder = new StringDecoder('utf8')
child.stdio[4].on('data', chunk => {
  pending += decoder.write(chunk)
  if (pending.length > 4000000) throw new Error('Oversized browser response')
  const frames = pending.split('\0')
  pending = frames.pop()
  for (const frame of frames) receive(JSON.parse(frame))
})

// This function runs in an isolated world, outside the page's JS environment.
// It accepts data selectors only, never code or a browser command.
function extract(config, expected) {
  if (location.href !== expected || document.readyState !== 'complete') return null
  const cards = document.querySelectorAll(config.row)
  if (!cards.length) return null
  if (cards.length > 200) throw new Error('Too many rows')
  let size = 0
  return Array.from(cards, card => Object.fromEntries(Object.entries(config.columns).map(([key, selector]) => {
    const link = selector.endsWith('@href')
    const query = link ? selector.slice(0, -5) : selector
    const el = query ? card.querySelector(query) : card
    const text = link ? el?.href : el?.innerText?.trim()
    if (typeof text !== 'string' || text.length > 512 || (size += text.length) > 160000)
      throw new Error('Missing column or result too large')
    return [key, text]
  })))
}

try {
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' })
  sessionId = (await send('Target.attachToTarget', { targetId, flatten: true })).sessionId
  await send('Network.enable')
  await send('Network.setBypassServiceWorker', { bypass: true })
  await send('Page.enable')
  await send('Fetch.enable', { patterns: [{ urlPattern: '*' }] })
  const nav = await send('Page.navigate', { url: url.href })
  if (nav.errorText) throw new Error('Navigation refused')
  const end = Date.now() + 12000
  let rows
  while (!denied && Date.now() < end) {
    const { frameTree } = await send('Page.getFrameTree')
    if (frameTree.frame.url === url.href) {
      const { executionContextId } = await send('Page.createIsolatedWorld', { frameId: nav.frameId })
      const expression = '(' + extract.toString() + ')(' + JSON.stringify(page) + ',' + JSON.stringify(url.href) + ')'
      const answer = await send('Runtime.evaluate', { expression, contextId: executionContextId, returnByValue: true })
      if (answer.exceptionDetails) throw new Error('Check columns')
      if (answer.result.value) {
        rows = answer.result.value
        break
      }
    }
    await pause(150)
  }
  if (!rows || denied || (await send('Page.getFrameTree')).frameTree.frame.url !== url.href)
    throw new Error('No authorized page')
  process.stdout.write(JSON.stringify({ rows, count, bytes }))
} catch {
  process.exitCode = 1
} finally {
  await send('Browser.close').catch(() => {})
}
