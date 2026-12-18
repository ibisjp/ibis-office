#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Bulk-download transition sounds (resource-list.txt) and optional fonts (font-list.txt) for self-hosting the
// browser version of ibisOffice (GitHub issue #425). Node.js standard library only (no packages to install).
//
//   node scripts/fetch-web-resources.mjs --out <dir> [--all | --sounds | --fonts]
//     [--sound-list <url-or-file>] [--font-list <url-or-file>] [--ids <id1,id2,...>]
//
// Writes:
//   <dir>/resource-list.txt            with relative url/license_url (sounds/<id>/<file>, sounds/<id>/LICENSE)
//   <dir>/sounds/<id>/<file>           unmodified bytes, verified against size (and sha256 when listed)
//   <dir>/sounds/<id>/LICENSE          licence file alongside each sound
//   <dir>/font-list.txt                with relative url/license_url (fonts/<id>/<file>, fonts/<id>/LICENSE)
//   <dir>/fonts/<id>/<file>            unmodified bytes, original filename preserved (IPA Font License v1.0)
//   <dir>/fonts/<id>/LICENSE           licence file alongside each font
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const DEFAULT_SOUND_LIST_URL = 'https://raw.githubusercontent.com/ibisjp/ibis-office/main/docs/resource-list.txt';
export const DEFAULT_FONT_LIST_URL = 'https://raw.githubusercontent.com/ibisjp/ibis-office/main/docs/font-list.txt';

const SAFE_NAME_RE = /^[A-Za-z0-9_-][A-Za-z0-9._-]*$/;

/** Matches `crates/ibis-office-shell/src/font_setup.rs::safe_name`: single safe filename or folder id, no traversal. */
export function isSafeName(name) {
  return typeof name === 'string' && SAFE_NAME_RE.test(name) && !name.includes('..');
}

/** Matches `crates/ibis-office-shell/src/font_setup.rs::safe_url`: https, or loopback http for local tests. */
export function isSafeUrl(raw) {
  if (typeof raw !== 'string') {
    return false;
  }
  let parsed;
  try {
    parsed = new URL(raw);
  } catch {
    return false;
  }
  if (parsed.protocol === 'https:') {
    return true;
  }
  if (parsed.protocol === 'http:') {
    const host = parsed.hostname;
    return host === '127.0.0.1' || host === 'localhost' || host === '[::1]' || host === '::1';
  }
  return false;
}

function sha256Hex(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

function isHttpSource(src) {
  return typeof src === 'string' && /^[A-Za-z][A-Za-z0-9+.-]*:\/\//.test(src);
}

function resolveEntryUrl(entryUrl, listSource) {
  if (typeof entryUrl !== 'string' || !entryUrl.trim()) {
    throw new Error('entry has an empty url');
  }
  let resolved;
  if (isHttpSource(entryUrl)) {
    resolved = entryUrl;
  } else if (isHttpSource(listSource)) {
    resolved = new URL(entryUrl, listSource).href;
  } else {
    throw new Error(`relative entry url "${entryUrl}" requires an HTTP(S) list source`);
  }
  if (!isSafeUrl(resolved)) {
    throw new Error(`refused unsafe URL: ${resolved}`);
  }
  return resolved;
}

function deriveId(row) {
  if (row.id !== undefined && row.id !== null) {
    return row.id;
  }
  if (typeof row.file === 'string') {
    const dot = row.file.lastIndexOf('.');
    const stem = dot > 0 ? row.file.slice(0, dot) : row.file;
    return stem.toLowerCase();
  }
  return '';
}

function ensureInside(rootDir, targetPath) {
  const root = resolve(rootDir);
  const abs = resolve(targetPath);
  if (abs !== root && !abs.startsWith(root + (process.platform === 'win32' ? '\\' : '/'))) {
    throw new Error(`refused path outside output directory: ${targetPath}`);
  }
  return abs;
}

async function fetchBytes(url) {
  if (!isSafeUrl(url)) {
    throw new Error(`refused unsafe URL: ${url}`);
  }
  const res = await fetch(url, { headers: { 'User-Agent': 'ibisOffice-fetch-web-resources' } });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} fetching ${url}`);
  }
  return Buffer.from(await res.arrayBuffer());
}

async function readListText(source) {
  if (isHttpSource(source)) {
    const bytes = await fetchBytes(source);
    return bytes.toString('utf8');
  }
  return readFileSync(source, 'utf8');
}

function writeAtomic(destPath, bytes) {
  mkdirSync(dirname(destPath), { recursive: true });
  const tmpPath = `${destPath}.tmp-${process.pid}-${randomBytes(6).toString('hex')}`;
  try {
    writeFileSync(tmpPath, bytes);
    renameSync(tmpPath, destPath);
  } catch (err) {
    rmSync(tmpPath, { force: true });
    throw err;
  }
}

function verifyExisting(destPath, expectedSize, expectedSha256) {
  if (!existsSync(destPath)) {
    return false;
  }
  const existing = readFileSync(destPath);
  if (typeof expectedSize === 'number' && existing.length !== expectedSize) {
    return false;
  }
  if (typeof expectedSha256 === 'string' && expectedSha256.length > 0) {
    return sha256Hex(existing) === expectedSha256.toLowerCase();
  }
  return existing.length > 0;
}

async function downloadVerified(url, destPath, expectedSize, expectedSha256) {
  if (verifyExisting(destPath, expectedSize, expectedSha256)) {
    return { skipped: true, bytes: readFileSync(destPath).length };
  }
  mkdirSync(dirname(destPath), { recursive: true });
  const tmpPath = `${destPath}.tmp-${process.pid}-${randomBytes(6).toString('hex')}`;
  try {
    const data = await fetchBytes(url);
    if (typeof expectedSize === 'number' && data.length !== expectedSize) {
      throw new Error(`size mismatch for ${url}: got ${data.length} bytes, expected ${expectedSize}`);
    }
    if (typeof expectedSha256 === 'string' && expectedSha256.length > 0) {
      const actual = sha256Hex(data);
      if (actual !== expectedSha256.toLowerCase()) {
        throw new Error(`sha256 mismatch for ${url}: got ${actual}, expected ${expectedSha256.toLowerCase()}`);
      }
    }
    writeFileSync(tmpPath, data);
    renameSync(tmpPath, destPath);
    return { skipped: false, bytes: data.length };
  } catch (err) {
    rmSync(tmpPath, { force: true });
    throw err;
  }
}

async function processList({ listSource, outDir, subdir, listFilename, idFilter, log }) {
  const text = await readListText(listSource);
  const lines = text.split(/\r?\n/);
  const rewrittenLines = [];
  let fetched = 0;
  let skipped = 0;
  let matched = 0;

  for (let idx = 0; idx < lines.length; idx++) {
    const rawLine = lines[idx];
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith('#')) {
      rewrittenLines.push(rawLine);
      continue;
    }
    let row;
    try {
      row = JSON.parse(trimmed);
    } catch (err) {
      throw new Error(`${listFilename}:${idx + 1}: invalid JSON: ${err.message}`);
    }
    if (!row || typeof row !== 'object' || Array.isArray(row)) {
      throw new Error(`${listFilename}:${idx + 1}: expected a JSON object`);
    }
    const id = deriveId(row);
    const file = row.file;
    if (!isSafeName(id)) {
      throw new Error(`${listFilename}:${idx + 1}: refused unsafe id "${id}"`);
    }
    if (!isSafeName(file)) {
      throw new Error(`${listFilename}:${idx + 1}: refused unsafe file "${file}"`);
    }
    if (idFilter && !idFilter.has(id)) {
      continue;
    }
    matched += 1;

    const size = row.size;
    if (size !== undefined && (typeof size !== 'number' || !Number.isInteger(size) || size < 0)) {
      throw new Error(`${listFilename}:${idx + 1}: invalid size for ${id}`);
    }
    const sha256 = row.sha256;
    if (sha256 !== undefined && (typeof sha256 !== 'string' || !/^[0-9a-fA-F]{64}$/.test(sha256))) {
      throw new Error(`${listFilename}:${idx + 1}: invalid sha256 for ${id}`);
    }

    const assetUrl = resolveEntryUrl(row.url, listSource);
    const destAsset = ensureInside(outDir, join(outDir, subdir, id, file));
    const assetRes = await downloadVerified(assetUrl, destAsset, size, sha256);
    if (assetRes.skipped) {
      skipped += 1;
    } else {
      fetched += 1;
    }
    log(`${assetRes.skipped ? 'kept' : 'fetched'} ${subdir}/${id}/${file} (${assetRes.bytes} bytes)`);

    const nextRow = { ...row, url: `${subdir}/${id}/${file}` };
    if (row.license_url) {
      const licUrl = resolveEntryUrl(row.license_url, listSource);
      const destLic = ensureInside(outDir, join(outDir, subdir, id, 'LICENSE'));
      const licRes = await downloadVerified(licUrl, destLic, undefined, undefined);
      log(`${licRes.skipped ? 'kept' : 'fetched'} ${subdir}/${id}/LICENSE (${licRes.bytes} bytes)`);
      nextRow.license_url = `${subdir}/${id}/LICENSE`;
    }
    rewrittenLines.push(JSON.stringify(nextRow));
  }

  const outListPath = ensureInside(outDir, join(outDir, listFilename));
  const outText = rewrittenLines.join('\n') + (text.endsWith('\n') ? '' : '\n');
  writeAtomic(outListPath, Buffer.from(outText, 'utf8'));
  return { matched, fetched, skipped, listPath: outListPath };
}

export async function fetchWebResources({
  outDir,
  sounds = true,
  fonts = true,
  soundList = DEFAULT_SOUND_LIST_URL,
  fontList = DEFAULT_FONT_LIST_URL,
  ids = null,
  log = () => {},
}) {
  if (!outDir) {
    throw new Error('--out <dir> is required');
  }
  if (!sounds && !fonts) {
    throw new Error('at least one of sounds or fonts must be enabled');
  }
  const absOut = resolve(outDir);
  mkdirSync(absOut, { recursive: true });
  const idFilter = ids && ids.length > 0 ? new Set(ids) : null;
  const result = { outDir: absOut };
  if (sounds) {
    result.sounds = await processList({
      listSource: soundList,
      outDir: absOut,
      subdir: 'sounds',
      listFilename: 'resource-list.txt',
      idFilter,
      log,
    });
  }
  if (fonts) {
    result.fonts = await processList({
      listSource: fontList,
      outDir: absOut,
      subdir: 'fonts',
      listFilename: 'font-list.txt',
      idFilter,
      log,
    });
  }
  return result;
}

function parseCliArgs(argv) {
  const opts = {
    outDir: null,
    sounds: null,
    fonts: null,
    soundList: DEFAULT_SOUND_LIST_URL,
    fontList: DEFAULT_FONT_LIST_URL,
    ids: null,
    help: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const next = () => {
      if (i + 1 >= argv.length) {
        throw new Error(`${a} requires a value`);
      }
      return argv[++i];
    };
    switch (a) {
      case '-h':
      case '--help':
        opts.help = true;
        break;
      case '--out':
        opts.outDir = next();
        break;
      case '--all':
        opts.sounds = true;
        opts.fonts = true;
        break;
      case '--sounds':
        opts.sounds = true;
        if (opts.fonts === null) opts.fonts = false;
        break;
      case '--fonts':
        opts.fonts = true;
        if (opts.sounds === null) opts.sounds = false;
        break;
      case '--sound-list':
        opts.soundList = next();
        break;
      case '--font-list':
        opts.fontList = next();
        break;
      case '--ids':
        opts.ids = next().split(',').map((s) => s.trim()).filter(Boolean);
        break;
      default:
        throw new Error(`unknown argument: ${a}`);
    }
  }
  if (opts.sounds === null && opts.fonts === null) {
    opts.sounds = true;
    opts.fonts = true;
  }
  return opts;
}

const HELP_TEXT = `Usage:
  node scripts/fetch-web-resources.mjs --out <dir> [--all | --sounds | --fonts] [--sound-list <url-or-file>] [--font-list <url-or-file>] [--ids <id1,id2,...>]

Downloads transition sounds (resource-list.txt) and/or fonts (font-list.txt) with each LICENSE into <dir>,
verifies size and sha256, and writes rewritten relative-path list files for self-hosting ibisOffice Web.
`;

async function main() {
  const opts = parseCliArgs(process.argv.slice(2));
  if (opts.help) {
    process.stdout.write(HELP_TEXT);
    return;
  }
  const summary = await fetchWebResources({
    ...opts,
    log: (msg) => process.stdout.write(`${msg}\n`),
  });
  const parts = [];
  if (summary.sounds) parts.push(`sounds: ${summary.sounds.matched} (${summary.sounds.fetched} fetched, ${summary.sounds.skipped} kept)`);
  if (summary.fonts) parts.push(`fonts: ${summary.fonts.matched} (${summary.fonts.fetched} fetched, ${summary.fonts.skipped} kept)`);
  process.stdout.write(`fetch-web-resources: ok (${parts.join(', ')}) -> ${summary.outDir}\n`);
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))) {
  main().catch((err) => {
    process.stderr.write(`fetch-web-resources: ${err.message}\n`);
    process.exit(1);
  });
}
