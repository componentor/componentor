// The same as host/src/engine.rs, with the browser's own engine: a clean copy for each call, and one function to ask with.
// There's no other way when an engine can't pause WebAssembly: then this fails, and says so.
let module

const text = (memory, both) => {
  const [from, length] = [Number(both >> 32n), Number(both & 0xffffffffn)]
  // A copy, so that nothing changes it while it's read.
  return new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array(memory.buffer, from, length).slice())
}

const waiting = new Map()
let last = 0
const askThePage = (question) =>
  new Promise((resolve) => {
    waiting.set(++last, resolve)
    postMessage({ ask: last, question })
  })

async function call(request) {
  let plugin
  const give = (value) => {
    const bytes = new TextEncoder().encode(value)
    const from = plugin.reserve(bytes.length) >>> 0
    new Uint8Array(plugin.memory.buffer, from, bytes.length).set(bytes)
    return [from, bytes.length]
  }
  const ask = async (from, length) => {
    const question = text(plugin.memory, (BigInt(from >>> 0) << 32n) | BigInt(length >>> 0))
    const [at, size] = give(await askThePage(question))
    return BigInt.asIntN(64, (BigInt(at) << 32n) | BigInt(size))
  }
  const instance = await WebAssembly.instantiate(module, { site: { ask: new WebAssembly.Suspending(ask) } })
  plugin = instance.exports
  const answer = await WebAssembly.promising(plugin.call)(...give(JSON.stringify(request)))
  return JSON.parse(text(plugin.memory, BigInt.asUintN(64, answer)))
}

onmessage = async ({ data }) => {
  if ('answer' in data) {
    waiting.get(data.ask)(data.answer)
    waiting.delete(data.ask)
    return
  }
  const reply = { id: data.id }
  try {
    if (data.wasm) {
      const begun = performance.now()
      module = await WebAssembly.compile(data.wasm)
      reply.answer = {
        compiling: performance.now() - begun,
        canPause: typeof WebAssembly.Suspending === 'function' && typeof WebAssembly.promising === 'function',
      }
    } else {
      reply.answer = await call(data.request)
    }
  } catch (error) {
    reply.error = `${error?.name}: ${error?.message}`
  }
  postMessage(reply)
}
