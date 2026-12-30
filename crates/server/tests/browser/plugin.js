// The smallest plugin, packed as a person would send it.
import { gzipSync } from 'node:zlib';

/** The numbers of WebAssembly: seven bits in each byte. */
const number = (value) => {
  const bytes = [];
  for (let left = value; ; left >>= 7) {
    const byte = left & 0x7f;
    // The next bit says whether it's below zero.
    if (left >> 7 === 0 && !(byte & 0x40)) return [...bytes, byte];
    bytes.push(byte | 0x80);
  }
};
const size = (value) => (value < 128 ? [value] : [(value & 0x7f) | 0x80, ...size(value >> 7)]);
const text = (words) => [...size(Buffer.byteLength(words)), ...Buffer.from(words)];
const section = (id, ...items) => {
  const content = [...size(items.length), ...items.flat()];
  return [id, ...size(content.length), ...content];
};
const body = (...code) => [...size(code.length + 2), 0, ...code, 0x0b];

/** It answers every call with the same. */
function code(answer) {
  const json = JSON.stringify({ ok: answer });
  return Buffer.from([
    0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
    ...section(1, [0x60, 1, 0x7f, 1, 0x7f], [0x60, 2, 0x7f, 0x7f, 1, 0x7e]),
    ...section(3, [0], [1]),
    ...section(5, [0, 1]),
    ...section(7, [...text('memory'), 2, 0], [...text('reserve'), 0, 0], [...text('call'), 0, 1]),
    ...section(10, body(0x41, ...number(1024)), body(0x42, ...number(Buffer.byteLength(json)))),
    ...section(11, [0, 0x41, 0, 0x0b, ...text(json)]),
  ]);
}

function entry(path, content) {
  const header = Buffer.alloc(512);
  const put = (at, words) => header.write(words, at, 'latin1');
  const octal = (value, length) => `${value.toString(8).padStart(length - 1, '0')}\0`;
  put(0, path);
  put(100, octal(0o644, 8));
  put(108, octal(0, 8));
  put(116, octal(0, 8));
  put(124, octal(content.length, 12));
  put(136, octal(0, 12));
  put(148, ' '.repeat(8));
  put(156, '0');
  put(257, 'ustar\x0000');
  put(148, octal(header.reduce((sum, byte) => sum + byte, 0), 7));
  return Buffer.concat([header, content, Buffer.alloc((512 - (content.length % 512)) % 512)]);
}

const file = (slug, entries) => ({
  name: `${slug}.tar.gz`,
  mimeType: 'application/gzip',
  buffer: gzipSync(Buffer.concat([...entries.map(([path, content]) => entry(`${slug}/${path}`, content)), Buffer.alloc(1024)])),
});

/** The file of a plugin that nobody has signed. That's enough in development. */
export function pack(manifest, answer = 'hello') {
  const about = { format: 1, author: 'Garden Club', componentor: '0.1.0', functions: { title: { example: 'a' } }, ...manifest };
  return file(about.slug, [['plugin.json', Buffer.from(JSON.stringify(about))], ['plugin.wasm', code(answer)]]);
}
