// What the guide tells people to run, to see and to press, read from the texts themselves.
import { readdirSync, readFileSync } from 'node:fs';

const folder = new URL('../../../../../docs/guide/', import.meta.url);
/** In English. The commands in another language must be the same, which texts.guide.js checks. */
export const PAGES = ['install', 'first-page', 'ai-tools', 'backup-and-upgrade', 'update'];
export const translations = () => readdirSync(folder).filter((name) => /\.\w+\.md$/.test(name));
const parts = (version) => version.split('.').map(Number);
const isBefore = (one, other) => { const at = parts(one).findIndex((part, place) => part !== parts(other)[place]); return at >= 0 && parts(one)[at] < parts(other)[at]; };
const [, newest] = readFileSync(new URL('../../Cargo.toml', folder), 'utf8').match(/^version = "(.*)"$/m);
/** What is true with the version of this source code, as crates/control-plane/src/guide.rs does it. */
export function read(name) {
  let isTrue = true;
  return readFileSync(new URL(name, folder), 'utf8').split('\n').filter((line) => {
    const mark = line.match(/^<!-- (?:(from|before) (\S+)|always) -->$/);
    if (!mark) return isTrue;
    isTrue = !mark[1] || isBefore(newest, mark[2]) === (mark[1] === 'before');
    return false;
  }).join('\n');
}

/** Every block: `where` its command runs, or nothing for what people see after the command before it. */
export function blocksOf(name) {
  const found = [];
  let block;
  for (const line of read(name).split('\n')) {
    const fence = line.match(/^( *)```(.*)$/);
    if (fence && !block) {
      const [kind, ...where] = fence[2].split(' ');
      block = { indent: fence[1].length, kind, where, lines: [] };
    } else if (fence) {
      found.push({ kind: block.kind, where: block.where, text: block.lines.join('\n'), sees: [] });
      block = undefined;
    } else block?.lines.push(line.slice(block.indent));
  }
  // An answer belongs to the command before it.
  for (const [at, { kind, text }] of found.entries()) if (kind === 'text') found[at - 1].sees.push(text);
  return found.filter(({ kind }) => kind !== 'text');
}

/** What is written in bold: names on the screen, and a few sentences. */
export const boldIn = (name) => [...read(name).replace(/```[\s\S]*?```/g, '').matchAll(/\*\*(.+?)\*\*/g)].map(([, words]) => words);

/** In bold, but not on a screen of ours. */
export const OTHERS = [
  'Terminal', 'PowerShell',
  'This is a test version.', 'Keep them private.', 'Keep `127.0.0.1:` before the port.',
  'Update to', 'Go back to', 'If your computer starts Componentor by itself,', 'systemd:', 'launchd:',
  'You decide, for each tool.', 'Some things it never can:', 'It ends by itself', 'You can end it at any time',
  'It works on the page that is open.', 'What it did is marked', 'Our page asks you first', 'It can\'t get to', 'It can take back what it did itself.',
  'It can make a new kind of content, such as recipes, if you allow it.',
  'It can change the header, the footer and other [templates](templates.md), if you allow it.',
  'It can also change [content types](content-types.md) that are there,',
];
/** Shown only behind a proxy that isn't trusted. */
export const RARE = ['Is there a proxy in front of this site?'];
