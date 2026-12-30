// The same plugin file as on the server, in the three engines. PLAYWRIGHT_BROWSERS_PATH says where the browsers are.
import { readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { isDeepStrictEqual } from 'node:util'
import { loadavg } from 'node:os'
import { chromium, firefox, webkit } from 'playwright'

const files = {
  '/': ['text/html', '<!doctype html><title>Trial</title>'],
  '/worker.js': ['text/javascript', await readFile(new URL('worker.js', import.meta.url))],
  '/page.js': ['text/javascript', await readFile(new URL('page.js', import.meta.url))],
  '/small.wasm': ['application/wasm', await readFile(new URL('../made/small.wasm', import.meta.url))],
  '/large.wasm': ['application/wasm', await readFile(new URL('../made/large.wasm', import.meta.url))],
}
const expected = JSON.parse(await readFile(new URL('../made/answers.json', import.meta.url), 'utf8'))
const server = createServer((request, response) => {
  const [type, body] = files[request.url] ?? []
  // The strictest policy that the plugin still runs with. `wasm-unsafe-eval` allows WebAssembly and no eval.
  const policy = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'"
  response.writeHead(type ? 200 : 404, { 'content-type': type ?? 'text/plain', 'content-security-policy': policy })
  response.end(body)
})
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
const address = `http://127.0.0.1:${server.address().port}/`

console.log(`Load ${loadavg()[0].toFixed(1)}\n`)
let failed = false
for (const kind of [chromium, firefox, webkit]) {
  const browser = await kind.launch()
  const page = await browser.newPage()
  await page.goto(address)
  const result = await page.evaluate(async ({ calls, site }) => {
    const { start } = await import('/page.js')
    const [small, large] = await Promise.all(['/small.wasm', '/large.wasm'].map(async (file) => (await fetch(file)).arrayBuffer()))
    const plugin = start({ entry: site, wait: 20 })
    const result = { ready: await plugin.send({ wasm: small }), answers: [], times: {} }
    for (const { function: name, input } of calls) {
      result.answers.push(await plugin.send({ request: { function: name, input } }))
    }
    result.asked = plugin.asked()
    result.remembers = []
    for (let i = 0; i < 2; i++) result.remembers.push(await plugin.send({ request: { function: 'remember', input: {} } }))
    for (const { function: name, input } of calls.slice(0, 2)) {
      const times = []
      for (let i = 0; i < 1000; i++) {
        const begun = performance.now()
        await plugin.send({ request: { function: name, input } })
        times.push(performance.now() - begun)
      }
      times.sort((a, b) => a - b)
      result.times[name] = [times[500], times[990]]
    }
    result.recursion = await plugin.send({ request: { function: 'recursion', input: {} } })
    result.memory = await plugin.send({ request: { function: 'memory', input: {} } })
    result.afterwards = await plugin.send({ request: { function: calls[0].function, input: calls[0].input } })
    result.loop = await plugin.send({ request: { function: 'loop', input: {} } }, 500)
    const second = start({ entry: site, wait: 0 })
    result.large = await second.send({ wasm: large })
    second.stop()
    return result
  }, expected)
  const same = result.answers.map(({ answer, error }, index) => error ?? isDeepStrictEqual(answer, expected.calls[index].answer))
  failed ||= same.some((one) => one !== true)
  console.log(kind.name(), browser.version())
  console.log('  ready', JSON.stringify(result.ready), '| large plugin', JSON.stringify(result.large))
  expected.calls.forEach((call, index) => console.log(`  ${call.function}: same answer as Wasmtime:`, same[index]))
  console.log('  questions that reached the page:', result.asked, '| counting in memory:', JSON.stringify(result.remembers))
  console.log('  median and p99 in ms:', JSON.stringify(result.times))
  for (const name of ['recursion', 'memory', 'afterwards', 'loop']) console.log(`  ${name}:`, JSON.stringify(result[name]).slice(0, 200))
  await browser.close()
}
server.close()
console.log(`\nLoad ${loadavg()[0].toFixed(1)}`)
process.exitCode = failed ? 1 : 0
