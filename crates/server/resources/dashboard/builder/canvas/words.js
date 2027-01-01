
// ---- A text on the page, as the page stores it: the characters, and marks on them that count whole characters.

/** Where somebody writes in an element, or null when it has no text of its own. */
const hostOf = (element) => (state.filled.has(idOf(element)) ? null : wordsOf(element));

/** Where the text of an element is, also when it comes from the entry. */
function wordsOf(element) {
  const { text } = kindOf(element);
  if (!text) return null;
  if (text === 'plain') return element.querySelector(':scope > span, :scope > .fold > .title > span');
  return element.querySelector(':scope > [data-words]') ?? element;
}

/** What can't be in a text, and what other programs write a new line with. The core has the last word. */
const LINES = /\r\n?|[\u000b\u000c\u2028\u2029]/g;
const CONTROL = /[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u200b\ufeff]/g;
const clean = (text) => {
  const kept = text.replace(LINES, '\n').replace(CONTROL, '');
  return kept.toWellFormed ? kept.toWellFormed() : kept;
};
/** Whether a link may go there, by the rules of the core. */
const isAddress = (href) => href.length <= 2000 && !/[\s\\\u0000-\u001f\u007f-\u009f]/.test(href)
  && (/^(\/(?!\/)|#)/.test(href) || /^https?:\/\/(?![:/?#])[^/?#@]+([/?#]|$)/i.test(href) || /^(mailto|tel):./i.test(href));

const LOOKS = { STRONG: 'bold', B: 'bold', EM: 'italic', I: 'italic' };

/** The pieces of a text, each with what it looks like. */
function runsIn(host) {
  const runs = [];
  const walk = (node, look) => {
    for (const child of node.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) runs.push({ ...look, text: clean(child.data.replaceAll('\u00a0', ' ')) });
      else if (child.nodeName === 'BR') runs.push({ ...look, text: '\n', isBreak: true });
      else if (child.nodeType === Node.ELEMENT_NODE && !idOf(child)) {
        const more = LOOKS[child.nodeName];
        const href = child.nodeName === 'A' && isAddress(child.getAttribute('href') ?? '') ? child.getAttribute('href') : null;
        walk(child, { ...look, ...(more && { [more]: true }), ...(href && { href }) });
      }
    }
  };
  walk(host, {});
  // Browsers keep an empty line open with a break at the end, and that one isn't written by anybody.
  if (runs.at(-1)?.isBreak) runs.pop();
  return runs.filter(({ text }) => text);
}

const count = (text) => [...text].length;

function storedFrom(runs) {
  let text = '';
  let at = 0;
  const marks = [];
  const open = {};
  for (const run of runs) {
    const from = at;
    text += run.text;
    at += count(run.text);
    for (const type of ['link', 'bold', 'italic']) {
      const value = type === 'link' ? run.href : run[type];
      if (value && open[type]?.value === value && open[type].mark.to === from) {
        open[type].mark.to = at;
      } else if (value) {
        const mark = { type, from, to: at, ...(type === 'link' && { href: value }) };
        marks.push(mark);
        open[type] = { mark, value };
      }
    }
  }
  return { text, marks };
}

/** The pieces of a text that is stored. */
function runsFrom(text, marks = []) {
  const letters = [...text];
  const edges = [...new Set([0, letters.length, ...marks.flatMap(({ from, to }) => [from, to])])].sort((one, other) => one - other);
  return edges.slice(1).map((to, index) => {
    const from = edges[index];
    const run = { text: letters.slice(from, to).join('') };
    for (const { type, href, ...mark } of marks) if (mark.from <= from && mark.to >= to) run[type === 'link' ? 'href' : type] = href ?? true;
    return run;
  }).filter((run) => run.text);
}

/** Without the spaces around it: a word that somebody is about to write begins with one, and the page doesn't show that. */
function bare(host) {
  const runs = runsIn(host);
  while (runs.length && !runs.at(-1).text.trimEnd()) runs.pop();
  while (runs.length && !runs[0].text.trimStart()) runs.shift();
  if (runs.length) runs[0].text = runs[0].text.trimStart();
  if (runs.length) runs.at(-1).text = runs.at(-1).text.trimEnd();
  return JSON.stringify(storedFrom(runs));
}
const isSameText = (one, other) => Boolean(one && other) && bare(one) === bare(other);

/** Put runs in an element as the page writes them. */
function write(host, runs) {
  const nodes = [];
  for (const run of runs) {
    const lines = run.text.split('\n').flatMap((line, index) => [...(index ? [document.createElement('br')] : []), ...(line ? [document.createTextNode(line)] : [])]);
    let inside = lines;
    for (const [is, name] of [[run.italic, 'em'], [run.bold, 'strong'], [run.href, 'a']]) {
      if (!is) continue;
      const element = document.createElement(name);
      if (name === 'a') element.setAttribute('href', run.href);
      element.append(...inside);
      inside = [element];
    }
    nodes.push(...inside);
  }
  host.replaceChildren(...nodes);
}

/** Where a place in the document is in a text, in characters as JavaScript counts them. */
function placeOf(host, node, offset) {
  const range = document.createRange();
  range.selectNodeContents(host);
  range.setEnd(node, offset);
  const part = document.createElement('div');
  part.append(range.cloneContents());
  return runsIn(part).reduce((sum, { text }) => sum + text.length, 0) + (endsWithBreak(part) ? 1 : 0);
}
const endsWithBreak = (part) => {
  let last = part.lastChild;
  while (last?.lastChild) last = last.lastChild;
  while (last && last.nodeType === Node.TEXT_NODE && !last.data) last = last.previousSibling ?? last.parentNode?.previousSibling;
  return last?.nodeName === 'BR';
};

/** And back: the node and the offset in it. */
function pointAt(host, place) {
  let left = place;
  const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
  let last = [host, host.childNodes.length];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (node.nodeName === 'BR') {
      if (left === 0) return [node.parentNode, [...node.parentNode.childNodes].indexOf(node)];
      left -= 1;
      last = [node.parentNode, [...node.parentNode.childNodes].indexOf(node) + 1];
    } else if (node.nodeType === Node.TEXT_NODE) {
      if (left <= node.length) return [node, left];
      left -= node.length;
      last = [node, node.length];
    }
  }
  return last;
}

/** The pieces between two places. */
function cut(runs, from, to = Infinity) {
  const found = [];
  let at = 0;
  for (const run of runs) {
    const text = run.text.slice(Math.max(from - at, 0), Math.max(to - at, 0));
    if (text) found.push({ ...run, text });
    at += run.text.length;
  }
  return found;
}
