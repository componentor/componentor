// The tools of this page for an AI in the browser (record 0005, decision 39a). The site says which there are for this person here,
// what they're called, and what they take. So this has no list, and nothing about any one of them.
//
// Each call goes to the site as the person who is signed in. What the site wants the person to agree to is asked here, in our own
// dialog. What is about the page that is open here goes through that page: see `open.js`.
import { offerTool } from './browser.js';
import { ask } from './ask.js';
import { Open } from './open.js';

/** What a tool hears when something stops it. An AI reads it, so it's in the language of the tools. */
const SAYS = {
  lost: 'the site could not be reached. Try again later, and look first whether it was done',
  no: 'the person said no. Do not ask for the same again unless they want it',
  over: 'the person has left this page or signed out',
};
const failed = (message) => ({ failed: true, error: { message } });

export class Tools {
  constructor({ tools: screen, person }) {
    Object.assign(this, { screen, person });
    // Nobody is here any more, or somebody else is.
    document.addEventListener('live', ({ detail }) => detail.name === 'end' && detail.why === 'signed_out' && this.stop());
    document.addEventListener('signed-in', ({ detail }) => (detail.isMe ? this.offer() : this.stop()));
    addEventListener('pagehide', () => this.stop());
    // A browser can bring a page back as it was.
    addEventListener('pageshow', ({ persisted }) => persisted && this.offer());
  }

  stop() {
    this.turn?.abort();
    this.turn = null;
  }

  /** Offer what this person may use here now. What was offered before isn't any more. */
  async offer() {
    this.stop();
    const turn = new AbortController();
    this.turn = turn;
    const { signal } = turn;
    const builder = document.querySelector('c-builder, c-editor');
    if (builder) {
      await customElements.whenDefined(builder.localName);
      this.open ??= new Open(await builder.isReady);
    }
    const { status, json } = await this.fetch('GET', `?${new URLSearchParams({ on: this.screen, ...(this.open && { entry: this.open.id }) })}`, null, signal);
    if (status !== 200 || signal.aborted) return;
    try {
      for (const tool of json.tools) await offerTool(tool, (input, stop) => this.run(tool, input, AbortSignal.any([signal, ...(stop ? [stop] : [])])), signal);
    } catch (error) {
      // They can leave between two of them.
      if (!signal.aborted) throw error;
    }
  }

  /** What the site said: its status, 0 when it didn't answer, and the rest. */
  async fetch(method, address, body, signal) {
    try {
      const response = await fetch(`/dashboard/tools${address}`, {
        method, signal, cache: 'no-store', body: body && JSON.stringify(body), headers: { 'x-person': this.person, ...(body ? { 'content-type': 'application/json' } : { 'x-by-itself': '1' }) },
      });
      return { status: response.status, json: await response.json() };
    } catch {
      return { status: 0, json: {} };
    }
  }

  /** Call a tool on the site. `more` is what this page says about the call. Gives what the site said, as an answer when it's a no. */
  async call(tool, input, more, signal) {
    const { status, json } = await this.fetch('POST', `/${tool.name}`, { arguments: input, ...more }, signal);
    signal.throwIfAborted();
    if (status === 200) return json;
    // They have signed out, or somebody else is here, and may do other things.
    if (status === 401 || status === 409) this.stop();
    return { failed: true, answer: { error: status ? json.error : { message: SAYS.lost } } };
  }

  async run(tool, input, signal) {
    if (signal.aborted) return failed(SAYS.over);
    const open = this.open?.id === input.id ? this.open : null;
    if (open) {
      // The site only knows what is saved, so what somebody has just written here goes there first.
      const problem = await open.save();
      signal.throwIfAborted();
      if (problem) return failed(problem);
      if (tool.changes_page && input.try !== true) return open.change((more) => this.call(tool, input, more, signal));
    }
    let said = await this.call(tool, input, {}, signal);
    if (said.asks) {
      if (!(await ask(said.asks, signal))) return failed(signal.aborted ? SAYS.over : SAYS.no);
      // They can have written something before they answered.
      const problem = await open?.save();
      signal.throwIfAborted();
      if (problem) return failed(problem);
      said = await this.call(tool, input, { agreed: true }, signal);
    }
    if (open && !tool.annotations.readOnlyHint) open.look();
    return said.failed ? { failed: true, ...said.answer } : said.answer;
  }
}
