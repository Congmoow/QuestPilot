import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptPath = fileURLToPath(import.meta.url);
const defaultRootDir = path.resolve(path.dirname(scriptPath), '..');

function relPath(rootDir, absPath) {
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

function stripRustComments(source) {
  const withoutBlocks = source.replace(/\/\*[\s\S]*?\*\//g, (comment) =>
    comment.replace(/[^\n]/g, ' '),
  );
  return withoutBlocks
    .split(/\r?\n/)
    .map((line) => line.replace(/\/\/.*$/, ''))
    .join('\n');
}

function lineNumberAt(source, index) {
  return source.slice(0, index).split('\n').length;
}

function findPatternLines(source, pattern) {
  const hits = [];
  const globalPattern = pattern.global ? pattern : new RegExp(pattern.source, `${pattern.flags}g`);
  for (const match of source.matchAll(globalPattern)) {
    hits.push(lineNumberAt(source, match.index ?? 0));
  }
  return hits;
}

function loadCargoMetadata(rootDir) {
  const raw = execFileSync(
    'cargo',
    [
      'metadata',
      '--no-deps',
      '--locked',
      '--format-version',
      '1',
      '--manifest-path',
      path.join(rootDir, 'Cargo.toml'),
    ],
    { cwd: rootDir, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] },
  );
  return JSON.parse(raw.replace(/^\uFEFF/, ''));
}

function packageByName(metadata, name) {
  return metadata?.packages.find((pkg) => pkg.name === name) ?? null;
}

function hasDirectDependency(pkg, packageName, { includeDev = true, includeBuild = true } = {}) {
  if (!pkg) return false;
  return pkg.dependencies.some((dep) => {
    if (dep.kind === 'dev' && !includeDev) return false;
    if (dep.kind === 'build' && !includeBuild) return false;
    // cargo metadata 的包身份位于 `name`，本地别名位于 `rename`，边界检查只比较 `name`。
    return dep.name === packageName;
  });
}

function workspacePackageNames(metadata) {
  const memberIds = new Set(metadata?.workspace_members ?? []);
  return new Set(
    (metadata?.packages ?? []).filter((pkg) => memberIds.has(pkg.id)).map((pkg) => pkg.name),
  );
}

export function checkRustArchitecture({
  rootDir = defaultRootDir,
  cargoMetadata = loadCargoMetadata(rootDir),
  hostDir = path.join(rootDir, 'apps', 'desktop', 'src-tauri', 'src'),
  appSourceDir = path.join(rootDir, 'crates', 'qp-app', 'src'),
  storePath = path.join(rootDir, 'crates', 'qp-store', 'src', 'store.rs'),
  reposDir = path.join(rootDir, 'crates', 'qp-store', 'src', 'repos'),
  statePath = path.join(rootDir, 'apps', 'desktop', 'src-tauri', 'src', 'state.rs'),
} = {}) {
  const normalizedRootDir = path.resolve(rootDir);
  const normalizedStatePath = path.resolve(statePath);
  const violations = [];
  const checks = [];
  const recordCheck = (name, ok, detail) => {
    checks.push({ name, ok, detail });
    if (!ok) violations.push(`[${name}] ${detail}`);
  };
  const workspaceNames = workspacePackageNames(cargoMetadata);

  // 1. qp-ingest 不得把 SQL 持久化依赖带入导入层。
  {
    const pkg = packageByName(cargoMetadata, 'qp-ingest');
    const forbidden = hasDirectDependency(pkg, 'sqlx');
    recordCheck(
      'qp-ingest-no-sqlx',
      Boolean(pkg) && !forbidden,
      !pkg
        ? 'cargo metadata did not contain qp-ingest'
        : forbidden
          ? 'crates/qp-ingest/Cargo.toml must not depend on the sqlx package'
          : 'OK (no direct sqlx dependency according to cargo metadata)',
    );
  }

  // 2. qp-store 只负责持久化实现，不直接派生 IPC 类型。
  {
    const pkg = packageByName(cargoMetadata, 'qp-store');
    const forbidden = hasDirectDependency(pkg, 'specta', {
      includeDev: false,
      includeBuild: false,
    });
    recordCheck(
      'qp-store-no-specta',
      Boolean(pkg) && !forbidden,
      !pkg
        ? 'cargo metadata did not contain qp-store'
        : forbidden
          ? 'crates/qp-store/Cargo.toml must not directly depend on specta'
          : 'OK (no direct specta dependency according to cargo metadata)',
    );
  }

  // 3. 领域层保持零 IO，并且不能反向依赖工作区实现 crate。
  {
    const pkg = packageByName(cargoMetadata, 'qp-domain');
    const ioCrates = ['sqlx', 'tokio', 'reqwest', 'keyring', 'tauri'];
    const forbiddenIo = ioCrates.filter((crate) =>
      hasDirectDependency(pkg, crate, { includeDev: false }),
    );
    const forbiddenWorkspace = pkg
      ? pkg.dependencies
          .filter((dependency) => dependency.kind !== 'dev' && workspaceNames.has(dependency.name))
          .map((dependency) => dependency.name)
      : [];
    recordCheck(
      'qp-domain-zero-io',
      Boolean(pkg) && forbiddenIo.length === 0 && forbiddenWorkspace.length === 0,
      !pkg
        ? 'cargo metadata did not contain qp-domain'
        : forbiddenIo.length > 0
          ? `crates/qp-domain/Cargo.toml must not depend on IO crates: ${forbiddenIo.join(', ')}`
          : forbiddenWorkspace.length > 0
            ? `qp-domain must not depend on workspace implementation crates: ${forbiddenWorkspace.join(', ')}`
            : `OK (none of ${ioCrates.join(', ')} or workspace crates in normal/build dependencies)`,
    );
  }

  // 4. 应用层只能依赖端口，不能依赖存储实现、桌面宿主或 SQL IO。
  {
    const pkg = packageByName(cargoMetadata, 'qp-app');
    const forbidden = [
      'qp-store',
      'questpilot-tauri',
      'sqlx',
      'reqwest',
      'tauri',
      'keyring',
    ].filter((crate) => hasDirectDependency(pkg, crate, { includeDev: false }));
    recordCheck(
      'qp-app-dependency-direction',
      Boolean(pkg) && forbidden.length === 0,
      !pkg
        ? 'cargo metadata did not contain qp-app'
        : forbidden.length === 0
          ? 'OK (no storage, host, or SQL IO dependency in normal/build dependencies)'
          : `qp-app must not depend on storage, host, or SQL IO crates: ${forbidden.join(', ')}`,
    );
  }

  // 5. qp-app 源码不得重新引入聚合后端或具体 SQLite 类型。
  {
    const files = collectRsFiles(path.resolve(appSourceDir));
    const hits = [];
    for (const file of files) {
      const lines = readFileSync(file, 'utf8').split(/\r?\n/);
      lines.forEach((line, idx) => {
        const code = line.replace(/\/\/.*$/, '');
        if (/\btrait\s+StoreBackend\b|\bSqliteStore\b/.test(code)) {
          hits.push(`${relPath(normalizedRootDir, file)}:${idx + 1}`);
        }
      });
    }
    recordCheck(
      'qp-app-no-concrete-store',
      hits.length === 0,
      hits.length === 0
        ? `OK (${files.length} files scanned)`
        : `qp-app must not mention StoreBackend or the concrete SqliteStore: ${hits.join(', ')}`,
    );
  }

  // 6. 宿主层只允许 state.rs 作为具体存储组合根，命令和桥接不能旁路端口。
  {
    const normalizedHostDir = path.resolve(hostDir);
    const files = collectRsFiles(normalizedHostDir);
    const bannedPatterns = [
      { name: 'SqliteStore', re: /\bSqliteStore\b/ },
      { name: 'current_store(', re: /\bcurrent_store\s*\(/ },
      { name: 'store_slot(', re: /\bstore_slot\s*\(/ },
      { name: 'secrets_handle(', re: /\bsecrets_handle\s*\(/ },
      { name: 'sqlx::', re: /\bsqlx::/ },
    ];
    const hits = [];
    for (const file of files) {
      const rel = relPath(normalizedRootDir, file);
      const isCompositionRoot = path.resolve(file) === normalizedStatePath;
      const code = stripRustComments(readFileSync(file, 'utf8'));
      for (const pattern of bannedPatterns) {
        if (isCompositionRoot && pattern.name === 'SqliteStore') continue;
        for (const line of findPatternLines(code, pattern.re)) {
          hits.push(`${rel}:${line} (${pattern.name})`);
        }
      }
      const portsPattern = isCompositionRoot
        ? /\.ports\s*\(\s*\)\s*(?:\.|\?|\[)/g
        : /\.ports\s*\(/g;
      for (const line of findPatternLines(code, portsPattern)) {
        hits.push(`${rel}:${line} (${isCompositionRoot ? 'state-ports-access' : 'ports('})`);
      }
    }
    recordCheck(
      'host-no-store-bypass',
      hits.length === 0,
      hits.length === 0
        ? `OK (${files.length} host files scanned; state.rs is the sole store composition root)`
        : `Host layers must not bypass qp-app services: ${hits.join(', ')}`,
    );
  }

  // 7. 保持仓储拆分和统一 HTTP/安全入口的防退化检查。
  {
    const normalizedStorePath = path.resolve(storePath);
    const normalizedReposDir = path.resolve(reposDir);
    const storeLines = readFileSync(normalizedStorePath, 'utf8').split(/\r?\n/).length;
    const repoFiles = collectRsFiles(normalizedReposDir).filter(
      (file) => path.basename(file) !== 'mod.rs',
    );
    const ok = storeLines <= 400 && existsSync(reposDir) && repoFiles.length >= 10;
    recordCheck(
      'qp-store-repo-decomposition',
      ok,
      ok
        ? `OK (store.rs: ${storeLines} lines <= 400, repos/: ${repoFiles.length} repo files >= 10)`
        : `Expected store.rs <= 400 lines (got ${storeLines}) and repos/ >= 10 repo files (got ${repoFiles.length})`,
    );
  }

  {
    const files = collectRsFiles(path.resolve(hostDir));
    const metadataHits = [];
    const clientHits = [];
    for (const file of files) {
      const rel = relPath(normalizedRootDir, file);
      const code = stripRustComments(readFileSync(file, 'utf8'));
      if (
        rel !== 'apps/desktop/src-tauri/src/security.rs' &&
        /\b(FORBIDDEN_METADATA_HOSTS|BLOCKED_METADATA_HOSTS)\b/.test(code)
      ) {
        metadataHits.push(rel);
      }
      if (
        rel !== 'apps/desktop/src-tauri/src/http_client.rs' &&
        /reqwest::Client::builder\s*\(/.test(code)
      ) {
        clientHits.push(rel);
      }
    }
    recordCheck(
      'unified-security-and-http-client',
      metadataHits.length === 0 && clientHits.length === 0,
      metadataHits.length === 0 && clientHits.length === 0
        ? `OK (${files.length} files scanned; HTTP Client construction is centralized)`
        : `Security/HTTP centralization violated — metadata hosts outside security.rs: [${metadataHits.join(', ')}]; client builders outside http_client.rs: [${clientHits.join(', ')}]`,
    );
  }

  return { ok: violations.length === 0, checks, violations, rootDir: normalizedRootDir };
}

function main() {
  try {
    const result = checkRustArchitecture();
    if (!result.ok) {
      console.error(`[arch:check:rust] FAILED — ${result.violations.length} violation(s) found:`);
      for (const violation of result.violations) console.error(`  ${violation}`);
      process.exitCode = 1;
      return;
    }
    console.log(
      `[arch:check:rust] OK — ${result.checks.length}/${result.checks.length} checks passed:`,
    );
    for (const check of result.checks) console.log(`  ✓ ${check.name}: ${check.detail}`);
  } catch (error) {
    console.error(
      `[arch:check:rust] FAILED — ${error instanceof Error ? error.message : String(error)}`,
    );
    process.exitCode = 1;
  }
}

if (path.resolve(process.argv[1] ?? '') === scriptPath) main();
