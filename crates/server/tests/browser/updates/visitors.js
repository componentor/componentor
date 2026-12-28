// Everything that people do with a site at once, without a pause, and what came of each of it.
import { randomUUID } from 'node:crypto';
import { Agent, request } from 'node:http';
import { photo } from '../pictures.js';

const pause = (ms) => new Promise((done) => { setTimeout(done, ms); });

/** Ask for something. `body` is a text, or a function that writes it. The answer is `{ status, text, headers }`. */
function ask({ port, agent, cookie, token }, method, path, body, more = {}) {
  const headers = { ...(cookie && { cookie, origin: `http://localhost:${port}`, 'sec-fetch-site': 'same-origin' }), ...(token && { authorization: `Bearer ${token}` }), ...(typeof body === 'string' && { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) }), ...more };
  return new Promise((done, fail) => {
    const asked = request({ host: '127.0.0.1', port, method, path, agent, headers: { host: `localhost:${port}`, ...headers } }, (answer) => {
      let text = '';
      answer.setEncoding('utf8').on('data', (piece) => { text += piece; }).on('error', fail).on('end', () => done({ status: answer.statusCode, text, headers: answer.headers }));
    });
    asked.on('error', fail);
    if (typeof body === 'function') body(asked).catch(fail);
    else asked.end(body);
  });
}

/** A page that must be there, with something on it. */
const reads = (path) => async (who) => {
  const answer = await ask(who, 'GET', path);
  return answer.status === 200 && answer.text ? answer : { ...answer, status: 599 };
};

export class Visitors {
  constructor(site) {
    this.site = site;
    this.failed = [];
    this.counts = {};
    this.longest = {};
    this.made = [];
    this.heard = new Map();
    this.isOver = false;
    this.running = [];
  }

  /** Do something that counts. What fails is written down, and nothing is tried again. */
  async count(kind, act) {
    const since = performance.now();
    try {
      const answer = await act();
      if (answer.status >= 400) this.failed.push([kind, answer.status, answer.text.slice(0, 300)]);
      return answer;
    } catch (error) {
      this.failed.push([kind, String(error.code ?? error)]);
      return null;
    } finally {
      this.counts[kind] = (this.counts[kind] ?? 0) + 1;
      this.longest[kind] = Math.max(this.longest[kind] ?? 0, Math.round(performance.now() - since));
    }
  }

  /** One who does the same again and again on one connection, as browsers do. */
  again(kind, wait, act, agent = new Agent({ keepAlive: true, maxSockets: 1 })) {
    this.running.push((async () => {
      while (!this.isOver) {
        await this.count(kind, () => act({ ...this.site, agent }));
        await pause(wait);
      }
      agent.destroy();
    })());
  }

  /** Those who only look at the site. */
  look() {
    for (const wait of [0, 7, 40]) this.again('pages', wait, reads('/'));
    this.again('new connections', 15, reads('/'), new Agent({ keepAlive: false }));
  }

  begin({ cookie, token, entry }) {
    this.look();
    this.again('dashboard', 50, (who) => reads('/dashboard')({ ...who, cookie }));
    // Each one needs the version that the one before left, so one that is lost or done twice shows in the next.
    let { version } = entry;
    this.again('saves', 120, async (who) => {
      const text = `Written ${this.counts.saves ?? 0}`;
      const answer = await ask({ ...who, cookie }, 'POST', `/api/v1/entries/${entry.id}/edits`, JSON.stringify({ version, edits: [{ do: 'replace_text', block: entry.block, text }] }));
      if (answer.status < 400) [version, this.written] = [JSON.parse(answer.text).entry.version, text];
      return answer;
    });
    this.again('MCP', 1200, async (who) => {
      const title = `Made ${randomUUID()}`;
      const call = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'create_content', arguments: { type: 'post', title } } };
      const answer = await ask({ ...who, token }, 'POST', '/mcp', JSON.stringify(call), { 'mcp-protocol-version': '2025-11-25', accept: 'application/json, text/event-stream' });
      const made = answer.status === 200 && JSON.parse(answer.text).result?.structuredContent;
      if (!made?.id) return { ...answer, status: 599 };
      this.made.push({ id: made.id, title });
      return answer;
    });
    this.running.push(this.listen(cookie));
    this.cookie = cookie;
  }

  /** The live connection, as a browser holds it: when it ends, there is a new one that says what was heard last. */
  async listen(cookie) {
    let last = null;
    while (!this.isOver) {
      await this.count('live connections', () => new Promise((done, fail) => {
        const path = '/dashboard/live';
        const headers = { host: `localhost:${this.site.port}`, cookie, 'sec-fetch-site': 'same-origin', ...(last && { 'last-event-id': last }) };
        const asked = request({ host: '127.0.0.1', port: this.site.port, path, headers }, (answer) => {
          this.stopListening = () => { answer.destroy(); done({ status: 200 }); };
          let text = '';
          answer.setEncoding('utf8').on('data', (piece) => {
            text += piece;
            const events = text.split('\n\n');
            text = events.pop();
            for (const event of events) {
              const field = (name) => event.match(new RegExp(`^${name}: ?(.*)$`, 'm'))?.[1];
              last = field('id') ?? last;
              if (field('event') === 'here') this.isListening = true;
              if (field('event') === 'news') this.heard.set(`${last} ${field('data')}`, (this.heard.get(`${last} ${field('data')}`) ?? 0) + 1);
              if (['again', 'end'].includes(field('event'))) this.failed.push(['live connections', event]);
            }
          }).on('error', fail).on('end', () => done({ status: answer.statusCode, text }));
        });
        asked.on('error', fail).end();
      }));
      // A browser waits longer. What happens meanwhile must be heard all the same.
      if (!this.isOver) await pause(500);
    }
  }

  /** Begin to send a picture, slowly, and send the rest when `until` is there. */
  upload(until) {
    const { name, buffer } = photo(`${randomUUID()}.png`, { note: 1_500_000 });
    let isOver = false;
    until.finally(() => { isOver = true; });
    const send = async (asked) => {
      let at = 0;
      for (; !isOver && at < buffer.length - 5000; at += 1000) {
        asked.write(buffer.subarray(at, at + 1000));
        await pause(100);
      }
      await until;
      asked.end(buffer.subarray(at));
    };
    return this.count('uploads', () => ask({ ...this.site, cookie: this.cookie }, 'POST', `/api/v1/media?name=${name}`, send, { 'content-type': 'image/png', 'content-length': buffer.length }));
  }

  /** Stop when each has had an answer to the last that they asked for. */
  async end() {
    this.isOver = true;
    this.stopListening?.();
    await Promise.all(this.running);
  }

  ask(method, path) {
    return ask({ ...this.site, cookie: this.cookie }, method, path);
  }
}
