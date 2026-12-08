import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const messagesDir = path.join(rootDir, 'apps', 'desktop', 'messages');
const locales = ['zh-CN', 'en'];

const readKeys = (locale) => {
  const filePath = path.join(messagesDir, `${locale}.json`);
  const parsed = JSON.parse(readFileSync(filePath, 'utf8'));
  return Object.keys(parsed)
    .filter((key) => !key.startsWith('$'))
    .sort();
};

const baseKeys = readKeys(locales[0]);
let hasError = false;

for (const locale of locales.slice(1)) {
  const keys = readKeys(locale);
  const missing = baseKeys.filter((k) => !keys.includes(k));
  const extra = keys.filter((k) => !baseKeys.includes(k));

  if (missing.length > 0 || extra.length > 0) {
    hasError = true;
    console.error(`[i18n:check] Locale "${locale}" keys mismatch against "${locales[0]}":`);
    if (missing.length > 0) console.error('  Missing:', missing.join(', '));
    if (extra.length > 0) console.error('  Extra:', extra.join(', '));
  }
}

if (hasError) {
  process.exit(1);
}

console.log(`[i18n:check] OK — ${baseKeys.length} keys synced across ${locales.join(', ')}.`);
