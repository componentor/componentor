// The page has the site's role. It answers later, not at once, as a site would.
let site
let last = 0

export function start(answers) {
  site = answers
  const worker = new Worker('/worker.js')
  const waiting = new Map()
  let asked = 0
  worker.onmessage = async ({ data }) => {
    if ('ask' in data) {
      asked++
      const { id } = JSON.parse(data.question)
      await new Promise((resolve) => setTimeout(resolve, site.wait))
      worker.postMessage({ ask: data.ask, answer: JSON.stringify({ ...site.entry, id }) })
      return
    }
    const { resolve, timer } = waiting.get(data.id)
    clearTimeout(timer)
    waiting.delete(data.id)
    resolve(data.error ? { error: data.error } : { answer: data.answer })
  }
  const send = (message, most = 20_000) =>
    new Promise((resolve) => {
      const id = ++last
      const timer = setTimeout(() => {
        // The clock outside the plugin.
        worker.terminate()
        resolve({ error: `ended by the page after ${most} ms` })
      }, most)
      waiting.set(id, { resolve, timer })
      worker.postMessage({ ...message, id })
    })
  return { send, asked: () => asked, stop: () => worker.terminate() }
}
