// How something of the page looks, drawn small beside it: a section to choose, or what is dragged. It's made by the core, as the
// page itself is, and shown in a shadow root, so that neither look reaches the other.

/** The look of the site, for a shadow root: there's no `html` and no `body` in one. Whatever is drawn with `look` already is as
 * the new one at once. */
export function lookOf(css, look = new CSSStyleSheet()) {
  look.replaceSync(css
    .replace(/:root\b/g, ':host')
    .replace(/(^|[\s,{}])html(?=[\s,:{])/g, '$1:host')
    .replace(/(^|[\s,{}])body(?=[\s,:{.])/g, '$1.body'));
  return look;
}

const own = new CSSStyleSheet();
own.replaceSync(`
  :host { display: block; overflow: hidden; text-align: start; }
  .width { height: 0; }
  .body { transform-origin: 0 0; margin: 0; pointer-events: none; user-select: none; -webkit-user-select: none; }
  .body.is-loose { min-height: 0; max-width: none; padding: 1rem; }
  /* A section that is shorter than its place has more of the page below it. */
  :host(.build-shot) { background: var(--color-page) !important; }
  .is-loose main, .is-part main { padding: 0; }
  .body.is-part { min-height: 0; padding: 0; }
  .is-loose .text { min-height: 0; margin: 0; padding: 0; }
  .is-loose .text > * { margin: 0 !important; width: auto !important; }
`);

/** Draw `html` with `css` in `host`, as if its window were `width` wide. `look` is that of the site. It's as large in the end as
 * the host is wide, or `most` pixels at most. `isPart` is for a header or a footer, which has nothing after it. */
export function draw(host, { html, css, look, width, isLoose = false, scale, isPart = false }) {
  const root = host.shadowRoot ?? host.attachShadow({ mode: 'open' });
  const more = new CSSStyleSheet();
  more.replaceSync(css);
  root.adoptedStyleSheets = [...(look ? [look] : []), more, own];
  const body = document.createElement('div');
  body.className = `body ${isLoose ? 'is-loose' : isPart ? 'is-built is-part' : 'is-built'}`;
  const main = document.createElement('main');
  const article = document.createElement('article');
  const text = document.createElement('div');
  text.className = 'text';
  text.innerHTML = html;
  // Nothing plays, and nothing can be reached with the keyboard.
  for (const frame of text.querySelectorAll('iframe')) frame.remove();
  for (const first of text.querySelectorAll('[autofocus]')) first.removeAttribute('autofocus');
  body.inert = true;
  article.append(text);
  main.append(article);
  body.append(main);
  // As wide as the host, and never higher: what is watched may not change by what is done when it does.
  const across = document.createElement('div');
  across.className = 'width';
  root.replaceChildren(across, body);
  body.style.width = `${width}px`;
  const fit = () => {
    const by = scale ?? across.clientWidth / width;
    body.style.transform = `scale(${by})`;
    host.style.height = `${Math.ceil(body.offsetHeight * by)}px`;
  };
  const watch = new ResizeObserver(fit);
  watch.observe(body);
  if (!scale) watch.observe(across);
  fit();
}
