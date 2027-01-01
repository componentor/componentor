
// ---- Showing the page. Only what is different is touched, so pictures don't blink and nobody loses their place in a text.

const look = new CSSStyleSheet();
const design = new CSSStyleSheet();
/** The rules for the fonts of the site, and the CSS that somebody wrote for all of it. */
const fonts = new CSSStyleSheet();
const siteCss = new CSSStyleSheet();
document.adoptedStyleSheets = [...document.adoptedStyleSheets, fonts, design, siteCss, look];

const read = (html) => {
  const template = document.createElement('template');
  template.innerHTML = html;
  // Nobody fills in a form while they build it.
  for (const field of template.content.querySelectorAll('input, textarea, select, button')) field.tabIndex = -1;
  return template.content;
};

/** Make `was` into `now`. Gives the node that is on the page after that. */
function become(was, now) {
  if (was.nodeType === Node.ELEMENT_NODE && idOf(was) && idOf(was) === idOf(now)) {
    if (writing?.element === was) return keepWriting(was, now);
    // What is shown can be from before the last letters. Then those come right after it, and nothing goes back meanwhile.
    if (isWaitingFor(was)) {
      if (restOf(was) !== restOf(now)) state.isStale = true;
      return was;
    }
  }
  if (was.nodeType !== now.nodeType || was.nodeName !== now.nodeName || idOf(was) !== idOf(now)) {
    was.replaceWith(now);
    return now;
  }
  if (was.nodeType !== Node.ELEMENT_NODE) {
    if (was.data !== now.data) was.data = now.data;
    return was;
  }
  for (const { name } of [...was.attributes]) if (!now.hasAttribute(name)) was.removeAttribute(name);
  for (const { name, value } of now.attributes) if (was.getAttribute(name) !== value) was.setAttribute(name, value);
  fill(was, now);
  return was;
}

/** Take away those that aren't there any more, before the others get their places. Then what stays is hardly ever moved, and a
 * browser takes the cursor out of something that is. */
function clear(holder, stays) {
  for (const child of [...holder.children]) if (idOf(child) && !stays.has(idOf(child)) && !isMade(idOf(child))) child.remove();
}

function fill(was, now) {
  clear(was, new Set([...now.children].map(idOf)));
  const known = new Map([...was.children].filter(idOf).map((child) => [idOf(child), child]));
  let at = was.firstChild;
  for (const child of [...now.childNodes]) {
    const key = idOf(child);
    if (isUnmade(key)) continue;
    const same = key ? known.get(key) : at && !idOf(at) && at.nodeName === child.nodeName ? at : null;
    if (!same) {
      was.insertBefore(child, at);
      continue;
    }
    if (same === at) at = at.nextSibling;
    else was.insertBefore(same, at);
    become(same, child);
  }
  while (at) {
    const next = at.nextSibling;
    if (!isMade(idOf(at))) at.remove();
    at = next;
  }
}

/** What is said in an empty place, so that nobody has to guess what it is. */
function hint(element) {
  const { hint: words, holds, text } = kindOf(element);
  if (words !== undefined) {
    const host = wordsOf(element);
    if (host && !host.textContent) host.dataset.hint = hostOf(element) ? words : say('from-none');
    else delete host?.dataset.hint;
  }
  // A point in a list can hold a list, and is no empty box without one.
  if (holds && !text) element.toggleAttribute('data-empty', !inside(element).length);
}

/** The words that somebody has written and that aren't stored: they stay where they stand. */
function withHeld(content) {
  for (const [id, { text, marks }] of state.held) {
    const element = content.querySelector(`[data-block="${CSS.escape(id)}"]`);
    if (element && hostOf(element)) write(hostOf(element), runsFrom(text, marks));
  }
  return content;
}

/** Whether whoever works on a header or a footer has seen where it is. */
let isSeen = false;

function show({ order, changed = [], html, css, types, filled = [], is_built: isBuilt, has_title: hasTitle, title, heard, held = [], isMine, number }) {
  wrote.heard = heard;
  // Where the cursor is: a browser forgets it when the element is moved, and it's needed when the element is gone after this.
  if (writing) Object.assign(writing, { part: chosenPart(), isHere: document.activeElement === writing.host });
  for (const map of [made, unmade]) for (const [id, { number }] of map) if (number <= heard) map.delete(id);
  state.types = { ...types, ...Object.fromEntries([...made].map(([id, { type }]) => [id, type])) };
  state.filled = new Set(filled);
  state.held = new Map(held);
  if (css !== undefined) look.replaceSync(css);
  const readAll = (one) => withHeld(read(one));
  if (html === undefined) {
    const news = new Map(changed);
    for (const [id, one] of changed) {
      const was = find(id);
      if (was) become(was, readAll(one).firstElementChild);
    }
    if (order) {
      const all = document.createElement('div');
      const here = new Map(inside(page).map((element) => [idOf(element), element]));
      const wanted = order.filter((id) => !isUnmade(id));
      for (const id of wanted) all.append(here.get(id)?.cloneNode(false) ?? readAll(news.get(id)).firstElementChild);
      arrange(wanted, here, all);
    }
  } else {
    const now = document.createElement('div');
    now.append(readAll(html));
    fill(page, now);
  }
  showHeld();
  const touched = html === undefined && !order ? changed.map(([id]) => find(id)).filter(Boolean) : [page];
  for (const element of touched) {
    for (const one of [element, ...element.querySelectorAll('[data-block]')]) if (idOf(one)) hint(one);
    const holder = element !== page && holderOf(element);
    if (holder && holder !== page) hint(holder);
  }
  page.toggleAttribute('data-empty', !page.childElementCount);
  if (!sitePart && !isTemplate) {
    // An empty page is about to be one of sections.
    if (templateAround) page.classList.toggle('is-written', !isBuilt && page.childElementCount > 0);
    else document.body.classList.toggle('is-built', isBuilt || !page.childElementCount);
    showTitle(hasTitle ? null : title);
  } else if (sitePart && !isSeen && page.childElementCount) {
    isSeen = true;
    sitePart.scrollIntoView({ block: 'nearest', behavior: 'instant' });
  }
  if (writing && !writing.element.isConnected) {
    // It's in something else now, or it's nowhere.
    const again = find(idOf(writing.element));
    if (again) goOnIn(again);
    else stray(isMine);
  } else if (writing?.isHere && document.activeElement !== writing.host) {
    writing.host.focus({ preventScroll: true });
    if (writing.part) choosePart(...writing.part);
  }
  askAgain();
  // What was written before this went out before it, so whoever hears this knows what was seen.
  if (!state.isStale) tell('shown', { number });
  drawAgain();
}

/** Something on the page around this one has changed what stands in a text that isn't stored. */
function showHeld() {
  for (const [id, { text, marks }] of state.held) {
    const element = find(id);
    if (!element || isWaitingFor(element)) continue;
    const runs = runsFrom(text, marks);
    const host = writing?.element === element ? writing.host : hostOf(element);
    if (!host || JSON.stringify(storedFrom(runsIn(host))) === JSON.stringify(storedFrom(runs))) continue;
    if (writing?.element === element) rewrite(runs);
    else write(host, runs);
  }
}

/** Something couldn't be shown while somebody wrote. It's asked for as soon as it can be. */
function askAgain() {
  if (!state.isStale || writing?.isComposing || wrote.heard < wrote.sent) return;
  state.isStale = false;
  tell('stale');
}

/** Put what is on the page itself in this order. */
function arrange(order, here, made) {
  const news = [...made.children];
  clear(page, new Set(order));
  let at = page.firstChild;
  order.forEach((id, index) => {
    const element = here.get(id) ?? news[index];
    if (element === at) at = at.nextSibling;
    else page.insertBefore(element, at);
  });
  while (at) {
    const next = at.nextSibling;
    if (!isMade(idOf(at))) at.remove();
    at = next;
  }
}

/** The title above the page, which visitors only see when there's no heading of level 1 on it. */
function showTitle(title) {
  if (templateAround) return showTitleAround(title);
  const article = page.parentElement;
  let heading = article.querySelector(':scope > h1');
  if (title === null) {
    heading?.remove();
    return;
  }
  if (!heading) {
    heading = document.createElement('h1');
    article.querySelector(':scope > .main-picture')?.after(heading) ?? article.prepend(heading);
  }
  if (heading.textContent !== title) heading.textContent = title;
}

/** What stands for the title in the template now. */
let titleThere = page.closest('main')?.dataset.title;

/** The same in the template around the page. */
function showTitleAround(title) {
  const headings = [...page.closest('main').querySelectorAll('h1')].filter((one) => !page.contains(one) && one.textContent.includes(titleThere));
  for (const heading of headings) {
    heading.hidden = title === null;
    if (title) heading.textContent = heading.textContent.replace(titleThere, () => title);
  }
  if (title && headings.length) titleThere = title;
}
