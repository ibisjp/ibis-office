// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// The language of the page (language.ts, K0129): the same language as the program's for the tags of language-tags.tsv (the file the program's test reads too), the 20 languages
// the list of crates/ibis-office-base/i18n/languages.tsv, a table fetched once and English's words where it could not be fetched.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { LANGUAGES, TableLoader, isEmbedded, isLanguageCode, languageCode, tableUrl } from '../language.js';

function readTable(name: string): string {
  // (The compiled test runs from target/www-test/test: the sources are found from the repository's root.)
  for (const base of ['../../../', '../../', '../']) {
    try {
      return readFileSync(new URL(name, new URL(base, import.meta.url)), 'utf8');
    } catch {
      // the next place
    }
  }
  throw new Error(`${name} not found`);
}

test('the languages of the browser agree with the program for every tag of the table', () => {
  const lines = readTable('www/test/language-tags.tsv').split('\n').filter((l) => l && !l.startsWith('#'));
  assert.ok(lines.length >= 60);
  for (const line of lines) {
    const [tags, code] = line.split('\t');
    const list = (tags ?? '').split(',').map((t) => t.trim()).filter(Boolean);
    assert.equal(languageCode(list), code, `${JSON.stringify(list)}`);
  }
});

test('the 20 languages are those of languages.tsv in its order', () => {
  const list = readTable('crates/ibis-office-base/i18n/languages.tsv')
    .split('\n')
    .filter((l) => l && !l.startsWith('#'))
    .map((l) => l.split('\t')[0]);
  assert.deepEqual([...LANGUAGES], list);
  assert.equal(LANGUAGES.length, 20);
  assert.ok(isLanguageCode('pl'));
  assert.equal(isEmbedded('pl'), false);
  assert.ok(isLanguageCode('zh-Hant'));
  for (const odd of ['xx', '', 'JA', 'PL', 'pl-PL', 'zh', 'ja-JP', 'auto', null, 3]) {
    assert.equal(isLanguageCode(odd), false, String(odd));
  }
});

test('a table is fetched once, and English and Japanese are not fetched', async () => {
  const asked: string[] = [];
  const loader = new TableLoader(
    {
      fetch: async (input) => {
        asked.push(String(input));
        return new Response('a.b\ttext\n', { status: 200 });
      },
    },
    'https://example.com/app/',
  );
  assert.equal(await loader.load('en'), null);
  assert.equal(await loader.load('ja'), null);
  assert.equal(await loader.load('xx'), null);
  const [one, two] = await Promise.all([loader.load('de'), loader.load('de')]);
  assert.equal(one, 'a.b\ttext\n');
  assert.equal(two, one);
  const [plOne, plTwo] = await Promise.all([loader.load('pl'), loader.load('pl')]);
  assert.equal(plOne, 'a.b\ttext\n');
  assert.equal(plTwo, plOne);
  assert.deepEqual(asked, ['https://example.com/app/i18n/de.tsv', 'https://example.com/app/i18n/pl.tsv']);
  assert.equal(isEmbedded('de'), false);
  assert.equal(isEmbedded('pl'), false);
  assert.equal(tableUrl('pl', 'https://example.com/app/index.html').href, 'https://example.com/app/i18n/pl.tsv');
  assert.equal(tableUrl('zh-Hant', 'https://example.com/app/index.html').href, 'https://example.com/app/i18n/zh-Hant.tsv');
});

test('a table that cannot be had is null, said once, and not asked for again', async () => {
  const warned: string[] = [];
  let calls = 0;
  const loader = new TableLoader(
    {
      fetch: async () => {
        calls += 1;
        return new Response('missing', { status: 404 });
      },
      warn: (m) => warned.push(m),
    },
    'https://example.com/app/',
  );
  assert.equal(await loader.load('ar'), null);
  assert.equal(await loader.load('ar'), null);
  assert.equal(calls, 1);
  assert.equal(warned.length, 1);
  const broken = new TableLoader({ fetch: async () => Promise.reject(new Error('offline')), warn: (m) => warned.push(m) }, 'https://example.com/app/');
  assert.equal(await broken.load('hi'), null);
  assert.equal(await broken.load('pl'), null);
  assert.equal(warned.length, 3);
  await broken.settled();
});
