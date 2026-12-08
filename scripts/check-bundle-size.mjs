import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const assetsDir = path.join(rootDir, 'apps', 'desktop', 'dist', 'assets');

// 首屏入口（index + vendor）gzip 体积预算上限（KB），超标直接阻断 CI
const MAX_INITIAL_JS_GZIP_KB = 250;
const MAX_SINGLE_CHUNK_GZIP_KB = 450;

if (!existsSync(assetsDir)) {
  console.error(`[size-check] Build output not found: ${assetsDir}. Run "pnpm run build" first.`);
  process.exit(1);
}

const jsFiles = readdirSync(assetsDir).filter((file) => file.endsWith('.js'));
let initialGzipBytes = 0;
let failed = false;

for (const file of jsFiles) {
  const raw = readFileSync(path.join(assetsDir, file));
  const gzipBytes = gzipSync(raw).byteLength;
  const gzipKb = gzipBytes / 1024;

  if (/^(index|vendor)-/.test(file)) {
    initialGzipBytes += gzipBytes;
  }

  if (gzipKb > MAX_SINGLE_CHUNK_GZIP_KB) {
    console.error(
      `[size-check] FAIL chunk ${file}: ${gzipKb.toFixed(1)} KB gzip > ${MAX_SINGLE_CHUNK_GZIP_KB} KB`,
    );
    failed = true;
  }
}

const initialGzipKb = initialGzipBytes / 1024;
console.log(
  `[size-check] Initial JS (index + vendor): ${initialGzipKb.toFixed(1)} KB gzip (budget: ${MAX_INITIAL_JS_GZIP_KB} KB)`,
);

if (initialGzipKb > MAX_INITIAL_JS_GZIP_KB) {
  console.error(
    `[size-check] FAIL initial bundle exceeded budget (${initialGzipKb.toFixed(1)} KB > ${MAX_INITIAL_JS_GZIP_KB} KB)`,
  );
  failed = true;
}

if (failed) {
  process.exit(1);
}
