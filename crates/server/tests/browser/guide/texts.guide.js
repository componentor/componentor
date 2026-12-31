import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { places } from './computers.js';
import { blocksOf, PAGES, RARE, read, translations } from './texts.js';

test('every command says where it runs, and there is a computer for each', () => {
  for (const page of PAGES) {
    for (const { kind, where, text } of blocksOf(`${page}.md`)) {
      expect(kind, text).toBe('sh');
      expect(where.length, text).toBeGreaterThan(0);
      for (const one of where) expect(places, text).toContain(one);
    }
  }
});

test('a translation has the same commands', () => {
  for (const name of translations()) expect(blocksOf(name), name).toEqual(blocksOf(name.replace(/\.\w+\.md$/, '.md')));
});

test('what is rarely shown is still what the dashboard says', () => {
  const words = readFileSync(new URL('../../../languages/en.ftl', import.meta.url), 'utf8');
  for (const one of RARE) expect(words).toContain(` = ${one}\n`);
});

test('no address to download from is in the texts', () => {
  for (const page of PAGES) {
    const addresses = read(`${page}.md`).match(/https:\/\/[^\s)]+/g) ?? [];
    const known = ['https://www.docker.com/products/docker-desktop/', 'https://claude.com/product/claude-code', 'https://developer.chrome.com/origintrials/', 'https://your-site.example'];
    expect(addresses.filter((one) => !known.includes(one))).toEqual([]);
  }
});
