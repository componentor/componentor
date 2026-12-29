// Hears what others do while a page is open, and brings the page up to date.
//
// One window of a browser listens for all of them, because browsers have few connections for each site. It holds a lock,
// and tells the others over a channel. Only windows that someone can see take part: a browser stops the others whenever
// it likes. One that comes back goes on from the last thing it heard, so nothing is missed.
//
// Every page gets an event `live` on the document: `news` with what changed, `again` when it has to read everything
// again, and `end`. A page that does something else than show itself again prevents the default.
//
// It also gets `reached` whenever a new connection to the site stands. A page that has lost a request says `lost`. Then
// the connection is made anew, because the old one can look fine long after it's gone. `isBack` says that there was one before
// which is gone now. Then what else went out on the old line may never be answered.
import { refresh } from './refresh.js';

/** How long to wait before the next try when the site doesn't answer, in seconds. */
const WAITS = [1, 2, 5, 10, 30, 60];

class Live {
  constructor(me, after) {
    this.me = me;
    this.last = after;
    this.name = `componentor live ${me}`;
    this.tries = 0;
    /** Whether there has been a connection since this window began to listen. */
    this.wasReached = false;
    // Without locks, as on a site without HTTPS, every window listens by itself.
    if (navigator.locks) {
      this.channel = new BroadcastChannel(this.name);
      this.channel.addEventListener('message', ({ data }) => this.told(data));
    }
    document.addEventListener('visibilitychange', () => (document.hidden ? this.rest() : this.begin()));
    addEventListener('pagehide', () => this.rest());
    addEventListener('pageshow', () => document.hidden || this.begin());
    document.addEventListener('lost', ({ detail }) => {
      if (this.source) this.doubt(detail.times);
      else this.channel?.postMessage({ name: 'lost', times: detail.times });
    });
    addEventListener('online', () => this.source?.readyState === EventSource.CLOSED && this.open());
    // Somebody has signed in, perhaps in a window that was opened for that. Those that stopped go on by themselves.
    this.arrivals = new BroadcastChannel('componentor signed in');
    this.arrivals.addEventListener('message', ({ data }) => {
      // `signed-in` says whether it's still the same person. What is on this page isn't somebody else's to save.
      document.dispatchEvent(new CustomEvent('signed-in', { detail: { isMe: data === me } }));
      if (data !== me) return;
      this.isOver = false;
      if (!document.hidden) this.begin();
      document.dispatchEvent(new CustomEvent('reached'));
    });
    this.arrivals.postMessage(me);
    if (!document.hidden) this.begin();
  }

  begin() {
    if (this.turn || this.isOver) return;
    const turn = { stop: new AbortController() };
    this.turn = turn;
    if (!this.channel) {
      this.open();
      return;
    }
    this.isWithOthers = false;
    this.channel.postMessage({ name: 'where' });
    navigator.locks
      .request(this.name, { signal: turn.stop.signal }, () => new Promise((done) => {
        turn.done = done;
        this.isWithOthers = true;
        this.channel.postMessage({ name: 'here', at: this.last });
        this.open();
      }))
      .catch(() => {});
  }

  rest() {
    const { turn } = this;
    this.turn = null;
    this.wasReached = false;
    this.close();
    turn?.stop.abort();
    turn?.done?.();
  }

  close() {
    clearTimeout(this.waiting);
    this.isReached = false;
    this.doubted = 0;
    this.source?.close();
    this.source = null;
  }

  open() {
    this.close();
    const source = new EventSource(`/dashboard/live?after=${this.last}`);
    this.source = source;
    for (const name of ['here', 'news', 'again', 'end']) {
      source.addEventListener(name, (event) => {
        this.tries = 0;
        const message = { name, at: Number(event.lastEventId), data: JSON.parse(event.data) };
        this.channel?.postMessage(message);
        this.hear(message);
        if (name === 'here') this.reach();
      });
    }
    // A browser tries again by itself when the connection is lost, but not when a server says no.
    source.addEventListener('error', () => {
      if (this.source === source) this.isReached = false;
      if (source.readyState !== EventSource.CLOSED || this.source !== source) return;
      this.wait(this.tries);
      this.tries += 1;
    });
  }

  /** Someone's request was lost. `times` is how often a new connection hasn't helped, and each one waits longer. */
  doubt(times) {
    // One is on its way already. It only comes sooner for a window that hasn't waited as long.
    if (!this.isReached && times >= this.doubted) return;
    this.isReached = false;
    this.doubted = times;
    if (times) this.wait(times - 1);
    else this.open();
  }

  wait(times) {
    clearTimeout(this.waiting);
    this.waiting = setTimeout(() => this.open(), WAITS[Math.min(times, WAITS.length - 1)] * 1000);
  }

  /** The site has answered on a new connection. */
  reach() {
    const isBack = this.wasReached;
    this.isReached = true;
    this.wasReached = true;
    this.channel?.postMessage({ name: 'reached', isBack });
    document.dispatchEvent(new CustomEvent('reached', { detail: { isBack } }));
  }

  /** What another window says. */
  told(message) {
    if (!this.turn) return;
    if (message.name === 'where') {
      if (this.source) this.channel.postMessage({ name: 'here', at: this.last });
      return;
    }
    if (message.name === 'lost') {
      if (this.source) this.doubt(message.times);
      return;
    }
    if (this.source) return;
    if (message.name === 'reached') {
      document.dispatchEvent(new CustomEvent('reached', { detail: { isBack: message.isBack } }));
      return;
    }
    if (!this.isWithOthers && message.name !== 'end') {
      if (message.name !== 'here') return;
      // The others were further when this one came, so it hasn't heard everything.
      this.isWithOthers = true;
      if (message.at > this.last) this.hear({ name: 'again', at: message.at });
      return;
    }
    this.hear(message);
  }

  hear({ name, at, data }) {
    if (name === 'end') {
      this.isOver = data.why === 'signed_out';
      if (this.isOver) this.rest();
    } else {
      if (name === 'news' && at <= this.last) return;
      this.last = at;
      if (name === 'here') return;
    }
    const event = new CustomEvent('live', { detail: { name, ...data }, cancelable: true });
    if (document.dispatchEvent(event)) this.show(name, data);
  }

  /** What a page that only shows something does. */
  async show(name, data) {
    if (name === 'end' && this.isOver) {
      // It shows nothing more to someone who has left.
      location.reload();
      return;
    }
    const isNew = await refresh();
    const place = document.querySelector('[data-live-said]');
    if (!isNew || !place || (data?.by?.user === this.me && data.by.kind === 'user')) return;
    // The same words twice are news too.
    place.textContent = place.dataset.liveSaid + (place.textContent.endsWith('\u00a0') ? '' : '\u00a0');
  }
}

const { after, me } = document.body.dataset;
// Every script of the page is ready to hear it by then.
if (after) document.addEventListener('DOMContentLoaded', () => new Live(me, Number(after)));
