import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function relPath(absPath) {
  return path.relative(rootDir, absPath).replace(/\\/g, '/');
}

function collectRsFiles(dir) {
  if (!existsSync(dir)) return [];
  const results = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      results.push(...collectRsFiles(full));
    } else if (entry.endsWith('.rs')) {
      results.push(full);
    }
  }
  return results.sort();
}

function parseTomlDependenciesSection(tomlText, sectionNames = ['dependencies']) {
  const deps = new Set();
  const sectionSet = new Set(sectionNames);
  let active = false;

  for (const rawLine of tomlText.split(/\r?\n/)) {
    const line = rawLine.replace(/#.*$/, '').trim();
    if (!line) continue;
    const sectionMatch = line.match(/^\[([^\]]+)\]$/);
    if (sectionMatch) {
      active = sectionSet.has(sectionMatch[1].trim());
      continue;
    }
    if (!active) continue;
    const keyMatch = line.match(/^([A-Za-z0-9_-]+)\s*=/);
    if (keyMatch) {
      deps.add(keyMatch[1]);
    }
  }

  return deps;
}

function stripRustLineComments(source) {
  return source
    .split(/\r?\n/)
    .map((line) => {
      const idx = line.indexOf('//');
      return idx >= 0 ? line.slice(0, idx) : line;
    })
    .join('\n');
}

const violations = [];
const checks = [];

function recordCheck(name, ok, detail) {
  checks.push({ name, ok, detail });
  if (!ok) violations.push(`[${name}] ${detail}`);
}

// 1. qp-ingest dependency boundary (no sqlx)
{
  const tomlPath = path.join(rootDir, 'crates', 'qp-ingest', 'Cargo.toml');
  const deps = parseTomlDependenciesSection(readFileSync(tomlPath, 'utf8'), [
    'dependencies',
    'dev-dependencies',
    'build-dependencies',
  ]);
  const forbidden = [...deps].filter((d) => d === 'sqlx');
  recordCheck(
    'qp-ingest-no-sqlx',
    forbidden.length === 0,
    forbidden.length === 0
      ? 'OK (no sqlx dependency)'
      : `crates/qp-ingest/Cargo.toml must not depend on sqlx (found: ${forbidden.join(', ')})`,
  );
}

// 2. qp-store dependency boundary (no direct specta)
{
  const tomlPath = path.join(rootDir, 'crates', 'qp-store', 'Cargo.toml');
  const deps = parseTomlDependenciesSection(readFileSync(tomlPath, 'utf8'), ['dependencies']);
  const forbidden = [...deps].filter((d) => d === 'specta');
  recordCheck(
    'qp-store-no-specta',
    forbidden.length === 0,
    forbidden.length === 0
      ? 'OK (no direct specta dependency)'
      : `crates/qp-store/Cargo.toml must not directly depend on specta (found: ${forbidden.join(', ')})`,
  );
}

// 3. qp-domain zero-IO boundary
{
  const tomlPath = path.join(rootDir, 'crates', 'qp-domain', 'Cargo.toml');
  const deps = parseTomlDependenciesSection(readFileSync(tomlPath, 'utf8'), ['dependencies']);
  const ioCrates = ['sqlx', 'tokio', 'reqwest', 'keyring', 'tauri'];
  const forbidden = ioCrates.filter((c) => deps.has(c));
  recordCheck(
    'qp-domain-zero-io',
    forbidden.length === 0,
    forbidden.length === 0
      ? `OK (none of ${ioCrates.join(', ')} in [dependencies])`
      : `crates/qp-domain/Cargo.toml must not depend on IO crates: ${forbidden.join(', ')}`,
  );
}

// 4. StoreBackend ban in crates/qp-app/src/**
{
  const files = collectRsFiles(path.join(rootDir, 'crates', 'qp-app', 'src'));
  const hits = [];
  for (const file of files) {
    const lines = readFileSync(file, 'utf8').split(/\r?\n/);
    lines.forEach((line, idx) => {
      const code = line.replace(/\/\/.*$/, '');
      if (/\btrait\s+StoreBackend\b/.test(code)) {
        hits.push(`${relPath(file)}:${idx + 1}`);
      }
    });
  }
  recordCheck(
    'qp-app-no-store-backend',
    hits.length === 0,
    hits.length === 0
      ? `OK (${files.length} files scanned)`
      : `trait StoreBackend must not be reintroduced: ${hits.join(', ')}`,
  );
}

// 5. Host command layer bypass ban
{
  const cmdDir = path.join(rootDir, 'apps', 'desktop', 'src-tauri', 'src', 'commands');
  const files = collectRsFiles(cmdDir);
  const bannedPatterns = [
    { name: 'SqliteStore', re: /\bSqliteStore\b/ },
    { name: 'current_store(', re: /\bcurrent_store\s*\(/ },
    { name: 'store_slot(', re: /\bstore_slot\s*\(/ },
    { name: 'secrets_handle(', re: /\bsecrets_handle\s*\(/ },
    { name: 'sqlx::', re: /\bsqlx::/ },
  ];
  const hits = [];
  for (const file of files) {
    const lines = readFileSync(file, 'utf8').split(/\r?\n/);
    lines.forEach((line, idx) => {
      const code = line.replace(/\/\/.*$/, '');
      for (const pat of bannedPatterns) {
        if (pat.re.test(code)) {
          hits.push(`${relPath(file)}:${idx + 1} (${pat.name})`);
        }
      }
    });
  }
  recordCheck(
    'commands-no-store-bypass',
    hits.length === 0,
    hits.length === 0
      ? `OK (${files.length} files scanned)`
      : `Host commands must not bypass qp-app services: ${hits.join(', ')}`,
  );
}

// 6. Repository decomposition guard
{
  const storePath = path.join(rootDir, 'crates', 'qp-store', 'src', 'store.rs');
  const storeLines = readFileSync(storePath, 'utf8').split(/\r?\n/).length;
  const reposDir = path.join(rootDir, 'crates', 'qp-store', 'src', 'repos');
  const repoFiles = collectRsFiles(reposDir).filter((f) => path.basename(f) !== 'mod.rs');
  const ok = storeLines <= 400 && existsSync(reposDir) && repoFiles.length >= 10;
  recordCheck(
    'qp-store-repo-decomposition',
    ok,
    ok
      ? `OK (store.rs: ${storeLines} lines <= 400, repos/: ${repoFiles.length} repo files >= 10)`
      : `Expected store.rs <= 400 lines (got ${storeLines}) and repos/ >= 10 repo files (got ${repoFiles.length})`,
  );
}

// 7. Unified network security & HTTP client guard
{
  const tauriSrc = path.join(rootDir, 'apps', 'desktop', 'src-tauri', 'src');
  const files = collectRsFiles(tauriSrc);
  const metadataHits = [];
  const clientHits = [];

  for (const file of files) {
    const rel = relPath(file);
    const code = stripRustLineComments(readFileSync(file, 'utf8'));
    if (
      rel !== 'apps/desktop/src-tauri/src/security.rs' &&
      /\b(FORBIDDEN_METADATA_HOSTS|BLOCKED_METADATA_HOSTS)\b/.test(code)
    ) {
      metadataHits.push(rel);
    }
    if (
      rel !== 'apps/desktop/src-tauri/src/http_client.rs' &&
      code.includes('OnceLock<Result<reqwest::Client')
    ) {
      clientHits.push(rel);
    }
  }

  recordCheck(
    'unified-security-and-http-client',
    metadataHits.length === 0 && clientHits.length === 0,
    metadataHits.length === 0 && clientHits.length === 0
      ? `OK (${files.length} files scanned)`
      : `Security/HTTP centralization violated — metadata hosts outside security.rs: [${metadataHits.join(', ')}]; client OnceLock outside http_client.rs: [${clientHits.join(', ')}]`,
  );
}

if (violations.length > 0) {
  console.error(`[arch:check:rust] FAILED — ${violations.length} violation(s) found:`);
  for (const v of violations) {
    console.error(`  ${v}`);
  }
  process.exit(1);
}

console.log(`[arch:check:rust] OK — ${checks.length}/${checks.length} checks passed:`);
for (const c of checks) {
  console.log(`  ✓ ${c.name}: ${c.detail}`);
}
