#!/usr/bin/env node
// NO-14: preview locales are generated from the Rust source of truth
// (src/i18n/mod.rs) for the key subset the preview UI uses (the
// `Translations` interface in src/preview/i18n.ts). Run without flags to
// regenerate; `--check` fails on drift (CI gate).
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const rustPath = join(root, 'src/i18n/mod.rs');
const tsPath = join(root, 'src/preview/i18n.ts');
const BEGIN = '// BEGIN GENERATED TRANSLATIONS (scripts/generate-preview-i18n.mjs)';
const END = '// END GENERATED TRANSLATIONS';

const ts = readFileSync(tsPath, 'utf8');
const iface = ts.match(/export interface Translations \{([\s\S]*?)\n\}/);
if (!iface) throw new Error('Translations interface not found');
const keys = [...iface[1].matchAll(/^\s+(\w+): string;/gm)].map((m) => m[1]);
const arrayKeys = [...iface[1].matchAll(/^\s+(\w+): string\[\];/gm)].map((m) => m[1]);
const langs = [...ts.matchAll(/\{ code: '(\w+)', nativeName:/g)].map((m) => m[1]);
if (langs.length !== 44) throw new Error(`expected 44 languages, found ${langs.length}`);

const rust = readFileSync(rustPath, 'utf8');

function parseRustString(raw) {
  // raw includes surrounding quotes; handle Rust escapes we use.
  return raw
    .slice(1, -1)
    .replace(/\\u\{([0-9a-fA-F]+)\}/g, (_, hex) => String.fromCodePoint(parseInt(hex, 16)))
    .replace(/\\n/g, '\n')
    .replace(/\\t/g, '\t')
    .replace(/\\r/g, '\r')
    .replace(/\\"/g, '"')
    .replace(/\\\\/g, '\\');
}

function rustTranslations(code) {
  const constName = `TR_${code.toUpperCase()}`;
  const start = rust.indexOf(`const ${constName}: Translations = Translations {`);
  if (start < 0) throw new Error(`${constName} not found in Rust i18n`);
  const block = rust.slice(start, rust.indexOf('\n};', start));
  const out = {};
  for (const m of block.matchAll(/^[ \t]+(\w+):\s*("(?:[^"\\]|\\.)*"),$/gm)) {
    out[m[1]] = parseRustString(m[2]);
  }
  for (const m of block.matchAll(/^[ \t]+(\w+): \[\n([\s\S]*?)\n[ \t]+\],$/gm)) {
    out[m[1]] = [...m[2].matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((x) =>
      parseRustString(`"${x[1]}"`),
    );
  }
  return out;
}

const lines = [BEGIN, 'export const TRANSLATIONS: Record<LangCode, Translations> = {'];
for (const code of langs) {
  const tr = rustTranslations(code);
  lines.push(`  '${code}': {`);
  for (const key of keys) {
    if (!(key in tr)) throw new Error(`Rust ${code} missing key ${key}`);
    lines.push(`    ${key}: ${JSON.stringify(tr[key])},`);
  }
  for (const key of arrayKeys) {
    if (!(key in tr)) throw new Error(`Rust ${code} missing array key ${key}`);
    lines.push(`    ${key}: [`);
    for (const value of tr[key]) lines.push(`      ${JSON.stringify(value)},`);
    lines.push('    ],');
  }
  lines.push('  },');
}
lines.push('};', END);
const generated = lines.join('\n');

const beginIdx = ts.indexOf(BEGIN);
const endIdx = ts.indexOf(END);
if (beginIdx < 0 || endIdx < 0) throw new Error('generated markers not found in i18n.ts');
const next = ts.slice(0, beginIdx) + generated + ts.slice(endIdx + END.length);

if (process.argv.includes('--check')) {
  if (next !== ts) {
    console.error('preview i18n drift: run `npm run generate:i18n`');
    process.exit(1);
  }
  console.log(`preview i18n in sync (${langs.length} languages x ${keys.length} keys)`);
} else {
  writeFileSync(tsPath, next);
  console.log(`generated preview i18n (${langs.length} languages x ${keys.length} keys)`);
}
