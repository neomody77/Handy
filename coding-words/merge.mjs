import { readFileSync, writeFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const [, , tier, copy] = process.argv;
assert(copy && ['core', 'extended'].includes(tier), 'node merge.mjs core|extended settings-copy.json');
const store = JSON.parse(readFileSync(copy, 'utf8'));
const existing = store.settings?.custom_words;
assert(Array.isArray(existing) && existing.every(w => typeof w === 'string'), 'Expected settings.custom_words array');
const { custom_words } = JSON.parse(readFileSync(new URL(tier + '.json', import.meta.url), 'utf8'));
const key = word => word.replace(/[^\p{L}\p{N}]/gu, '').toLowerCase();
const seen = new Set(existing.map(key));
for (const word of custom_words) {
  if (!seen.has(key(word))) existing.push(word);
  seen.add(key(word));
}
writeFileSync(copy + '.merged.json', JSON.stringify(store, null, 2) + '\n', { flag: 'wx', mode: 0o600 });
