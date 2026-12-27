import { execFileSync } from 'node:child_process';
import { existsSync, lstatSync, readdirSync, realpathSync, rmSync, statSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

const HEX_HASH_RE = /^[0-9a-f]{16}$/;
const INC_HASH_RE = /^(.+)-[0-9a-z]{10,16}$/;
const LEGACY_HASH_RE = /^(.+)-[0-9a-f]{16}$/;
const COMPILED_EXTS = new Set(['.exe', '.rlib', '.lib', '.dll', '.so', '.dylib', '.a']);
const ROOT_ARTIFACT_EXTS = new Set([
  '.exe',
  '.pdb',
  '.lib',
  '.dll',
  '.rlib',
  '.rmeta',
  '.d',
  '.exp',
  '.so',
  '.dylib',
  '.a',
]);

function printHelp() {
  console.log(`用法: node scripts/clean-rust-cache.mjs [选项]

智能清理 Cargo target 目录中的重复 hash 副本、旧版僵尸产物与膨胀的 incremental 缓存，
原生兼容 Cargo 1.100+ 新 build/<crate>/<hash>/ 布局与旧 deps/ 布局，保留热依赖缓存避免全量重编。

选项:
  -n, --dry-run                 仅预览将清理的条目与可释放空间，不执行删除
  --keep <N>                    每类产物保留最新 N 份 hash 副本（默认: 1，按单元分类保留热缓存）
  --keep-incremental <N>        incremental 每个 crate 保留最新 N 份副本（默认与 --keep 相同，上限 2）
  --max-age-days <D>            额外清理超过 D 天未访问的产物（不含每组最新 1 份，配合 --expire-all 可全清）
  --expire-all                  与 --max-age-days 配合时，连同超期未访问的最后 1 份也清理
  --min-age-sec <S>             保护最近 S 秒内刚写入的产物，防止与并发构建冲突（默认: 60）
  --profile <name>              仅处理指定 profile 目录（可重复传入，默认扫描全部 profile）
  --target-dir <path>           显式指定 Cargo target 目录（默认读 CARGO_TARGET_DIR 或 ./target）
  --compress                    Windows 下清理完成后对 target 目录执行 NTFS 透明压缩
  -h, --help                    显示帮助信息
`);
}

function parseArgs(argv) {
  const opts = {
    dryRun: false,
    keep: 1,
    keepIncremental: null,
    maxAgeDays: null,
    expireAll: false,
    minAgeSec: 60,
    profiles: [],
    targetDir: null,
    compress: false,
    help: false,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '-n' || arg === '--dry-run') {
      opts.dryRun = true;
    } else if (arg === '-h' || arg === '--help') {
      opts.help = true;
    } else if (arg === '--expire-all') {
      opts.expireAll = true;
    } else if (arg === '--compress') {
      opts.compress = true;
    } else if (arg === '--keep') {
      opts.keep = Number.parseInt(argv[++i], 10);
    } else if (arg === '--keep-incremental') {
      opts.keepIncremental = Number.parseInt(argv[++i], 10);
    } else if (arg === '--max-age-days') {
      opts.maxAgeDays = Number.parseFloat(argv[++i]);
    } else if (arg === '--min-age-sec') {
      opts.minAgeSec = Number.parseFloat(argv[++i]);
    } else if (arg === '--profile') {
      const name = argv[++i];
      const parts = name?.split(/[\\/]/);
      if (
        !parts ||
        parts.some((part) => !part || part === '.' || part === '..' || part.includes(':'))
      ) {
        throw new Error(
          '--profile 必须是 target 内的相对目录名，例如 debug 或 <target-triple>/debug',
        );
      }
      opts.profiles.push(path.join(...parts));
    } else if (arg === '--target-dir') {
      opts.targetDir = path.resolve(argv[++i]);
    } else {
      throw new Error(`未知参数: ${arg}`);
    }
  }

  if (!Number.isInteger(opts.keep) || opts.keep < 1) {
    throw new Error('--keep 必须是大于等于 1 的整数');
  }
  if (opts.keepIncremental === null) {
    opts.keepIncremental = Math.min(opts.keep, 2);
  }
  if (!Number.isInteger(opts.keepIncremental) || opts.keepIncremental < 0) {
    throw new Error('--keep-incremental 必须是非负整数');
  }
  if (opts.maxAgeDays !== null && (!Number.isFinite(opts.maxAgeDays) || opts.maxAgeDays < 0)) {
    throw new Error('--max-age-days 必须是非负数字');
  }
  if (!Number.isFinite(opts.minAgeSec) || opts.minAgeSec < 0) {
    throw new Error('--min-age-sec 必须是非负数字');
  }

  return opts;
}

function formatBytes(bytes) {
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  const mb = bytes / 1024 ** 2;
  if (mb >= 1) return `${mb.toFixed(1)} MB`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function safeReaddir(dir) {
  try {
    return readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
}

function safeStat(filePath) {
  try {
    return statSync(filePath, { bigint: true });
  } catch {
    return null;
  }
}

function inodeKey(st) {
  if (!st || st.ino === 0n) return null;
  return `${st.dev}:${st.ino}`;
}

/**
 * 收集目录树下的文件元信息（含 inode 去重键、最新修改时间与逻辑体积）
 */
function inspectDirTree(dirPath) {
  let latestMtimeMs = 0;
  let logicalBytes = 0;
  let fileCount = 0;
  const inodes = new Map(); // inodeKey -> bytes

  const stack = [dirPath];
  while (stack.length > 0) {
    const current = stack.pop();
    const entries = safeReaddir(current);
    for (const entry of entries) {
      const fullPath = path.join(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(fullPath);
        continue;
      }
      if (!entry.isFile()) continue;
      const st = safeStat(fullPath);
      if (!st) continue;
      const size = Number(st.size);
      const mtimeMs = Number(st.mtimeMs);
      fileCount += 1;
      logicalBytes += size;
      if (mtimeMs > latestMtimeMs) latestMtimeMs = mtimeMs;
      const key = inodeKey(st);
      if (key) {
        inodes.set(key, size);
      }
    }
  }

  if (latestMtimeMs === 0) {
    const dirStat = safeStat(dirPath);
    if (dirStat) latestMtimeMs = Number(dirStat.mtimeMs);
  }

  return { latestMtimeMs, logicalBytes, fileCount, inodes };
}

function looksLikeProfileDir(dirPath) {
  if (!existsSync(dirPath)) return false;
  return (
    existsSync(path.join(dirPath, '.cargo-lock')) ||
    existsSync(path.join(dirPath, 'build')) ||
    existsSync(path.join(dirPath, 'deps')) ||
    existsSync(path.join(dirPath, 'incremental'))
  );
}

function looksLikeCargoTargetDir(targetDir) {
  if (!existsSync(targetDir)) return false;
  if (
    existsSync(path.join(targetDir, '.rustc_info.json')) ||
    existsSync(path.join(targetDir, 'CACHEDIR.TAG'))
  ) {
    return true;
  }
  return safeReaddir(targetDir).some(
    (entry) => entry.isDirectory() && looksLikeProfileDir(path.join(targetDir, entry.name)),
  );
}

function discoverProfileDirs(targetDir, explicitProfiles) {
  if (explicitProfiles.length > 0) {
    return explicitProfiles
      .map((name) => path.join(targetDir, name))
      .filter((dir) => looksLikeProfileDir(dir));
  }

  const found = [];
  for (const entry of safeReaddir(targetDir)) {
    if (!entry.isDirectory() || entry.name === 'tmp' || entry.name === 'doc') continue;
    const candidate = path.join(targetDir, entry.name);
    if (looksLikeProfileDir(candidate)) {
      found.push(candidate);
      continue;
    }
    // 支持交叉编译目录结构 <target-triple>/<profile>
    for (const sub of safeReaddir(candidate)) {
      if (!sub.isDirectory()) continue;
      const subCandidate = path.join(candidate, sub.name);
      if (looksLikeProfileDir(subCandidate)) {
        found.push(subCandidate);
      }
    }
  }
  return found;
}

/**
 * 识别 Cargo 1.100 build/<crate>/<hash>/ 单元分类，避免将 check(.rmeta) 与 build(.rlib/.exe) 混排
 */
function classifyBuildUnit(hashDir) {
  const fpDir = path.join(hashDir, 'fingerprint');
  const outDir = path.join(hashDir, 'out');
  const hasRunDir = existsSync(path.join(hashDir, 'run'));

  let unitName = 'unknown';
  let invokedMtimeMs = 0;

  for (const entry of safeReaddir(fpDir)) {
    if (!entry.isFile()) continue;
    if (entry.name === 'invoked.timestamp') {
      const st = safeStat(path.join(fpDir, entry.name));
      if (st) invokedMtimeMs = Number(st.mtimeMs);
    } else if (entry.name.endsWith('.json')) {
      unitName = entry.name.slice(0, -'.json'.length);
    }
  }

  let hasCompiled = false;
  let hasRmeta = false;
  for (const entry of safeReaddir(outDir)) {
    if (!entry.isFile()) continue;
    const ext = path.extname(entry.name).toLowerCase();
    if (COMPILED_EXTS.has(ext)) hasCompiled = true;
    if (ext === '.rmeta') hasRmeta = true;
  }

  let artifactClass = 'other';
  if (hasRunDir || unitName.startsWith('run-build-script')) {
    artifactClass = 'build-out';
  } else if (hasCompiled) {
    artifactClass = 'compiled';
  } else if (hasRmeta) {
    artifactClass = 'check';
  }

  return { unitKey: `${unitName}::${artifactClass}`, invokedMtimeMs };
}

function shouldPruneItem(rank, ageMs, opts, keepLimit) {
  if (ageMs < opts.minAgeSec * 1000) return false;
  if (rank >= keepLimit) return true;
  if (opts.maxAgeDays !== null) {
    const maxAgeMs = opts.maxAgeDays * 24 * 60 * 60 * 1000;
    if (ageMs > maxAgeMs && (opts.expireAll || rank >= 1)) {
      return true;
    }
  }
  return false;
}

function planProfileCleanup(profileDir, opts, nowMs) {
  const buildDir = path.join(profileDir, 'build');
  const incrementalDir = path.join(profileDir, 'incremental');
  const depsDir = path.join(profileDir, 'deps');

  const keptInodes = new Map();
  const prunedInodes = new Map();
  const dirsToRemove = [];
  const filesToRemove = [];
  const summaryByCategory = {
    build: { kept: 0, pruned: 0, bytes: 0 },
    incremental: { kept: 0, pruned: 0, bytes: 0 },
    deps: { kept: 0, pruned: 0, bytes: 0 },
    rootLinks: { pruned: 0, bytes: 0 },
  };
  const crateSavings = new Map();

  // 1. 扫描 Cargo 1.100 build/<crate>/<hash>/（同时兼容旧版 build/<crate>-<hash>/）
  if (existsSync(buildDir)) {
    const legacyGroups = new Map();

    for (const crateEntry of safeReaddir(buildDir)) {
      if (!crateEntry.isDirectory()) continue;
      const cratePath = path.join(buildDir, crateEntry.name);
      const subEntries = safeReaddir(cratePath);
      const hashSubdirs = subEntries.filter((e) => e.isDirectory() && HEX_HASH_RE.test(e.name));

      if (hashSubdirs.length > 0) {
        const unitGroups = new Map();
        for (const hashEntry of hashSubdirs) {
          const hashPath = path.join(cratePath, hashEntry.name);
          const info = inspectDirTree(hashPath);
          const { unitKey, invokedMtimeMs } = classifyBuildUnit(hashPath);
          const sortMtime = Math.max(info.latestMtimeMs, invokedMtimeMs);
          if (!unitGroups.has(unitKey)) unitGroups.set(unitKey, []);
          unitGroups.get(unitKey).push({
            crate: crateEntry.name,
            path: hashPath,
            sortMtime,
            ...info,
          });
        }

        for (const items of unitGroups.values()) {
          items.sort((a, b) => b.sortMtime - a.sortMtime);
          items.forEach((item, rank) => {
            const ageMs = Math.max(0, nowMs - item.sortMtime);
            if (shouldPruneItem(rank, ageMs, opts, opts.keep)) {
              dirsToRemove.push({ path: item.path, category: 'build', crate: item.crate });
              summaryByCategory.build.pruned += 1;
              summaryByCategory.build.bytes += item.logicalBytes;
              crateSavings.set(item.crate, (crateSavings.get(item.crate) ?? 0) + item.logicalBytes);
              for (const [k, sz] of item.inodes) prunedInodes.set(k, sz);
            } else {
              summaryByCategory.build.kept += 1;
              for (const [k, sz] of item.inodes) keptInodes.set(k, sz);
            }
          });
        }
        continue;
      }

      // 兼容旧版布局 build/<crate>-<16hex>/
      const legacyMatch = crateEntry.name.match(LEGACY_HASH_RE);
      if (legacyMatch) {
        const prefix = legacyMatch[1];
        const info = inspectDirTree(cratePath);
        if (!legacyGroups.has(prefix)) legacyGroups.set(prefix, []);
        legacyGroups.get(prefix).push({
          crate: prefix,
          path: cratePath,
          sortMtime: info.latestMtimeMs,
          ...info,
        });
      }
    }

    for (const items of legacyGroups.values()) {
      items.sort((a, b) => b.sortMtime - a.sortMtime);
      items.forEach((item, rank) => {
        const ageMs = Math.max(0, nowMs - item.sortMtime);
        if (shouldPruneItem(rank, ageMs, opts, opts.keep)) {
          dirsToRemove.push({ path: item.path, category: 'build', crate: item.crate });
          summaryByCategory.build.pruned += 1;
          summaryByCategory.build.bytes += item.logicalBytes;
          crateSavings.set(item.crate, (crateSavings.get(item.crate) ?? 0) + item.logicalBytes);
          for (const [k, sz] of item.inodes) prunedInodes.set(k, sz);
        } else {
          summaryByCategory.build.kept += 1;
          for (const [k, sz] of item.inodes) keptInodes.set(k, sz);
        }
      });
    }
  }

  // 2. 扫描 incremental/<crate>-<hash>/
  if (existsSync(incrementalDir)) {
    const incGroups = new Map();
    for (const entry of safeReaddir(incrementalDir)) {
      if (!entry.isDirectory()) continue;
      const match = entry.name.match(INC_HASH_RE);
      if (!match) continue;
      const prefix = match[1];
      const fullPath = path.join(incrementalDir, entry.name);
      const info = inspectDirTree(fullPath);
      if (!incGroups.has(prefix)) incGroups.set(prefix, []);
      incGroups.get(prefix).push({
        crate: prefix,
        path: fullPath,
        sortMtime: info.latestMtimeMs,
        ...info,
      });
    }

    for (const items of incGroups.values()) {
      items.sort((a, b) => b.sortMtime - a.sortMtime);
      items.forEach((item, rank) => {
        const ageMs = Math.max(0, nowMs - item.sortMtime);
        if (shouldPruneItem(rank, ageMs, opts, opts.keepIncremental)) {
          dirsToRemove.push({ path: item.path, category: 'incremental', crate: item.crate });
          summaryByCategory.incremental.pruned += 1;
          summaryByCategory.incremental.bytes += item.logicalBytes;
          const label = `incremental/${item.crate}`;
          crateSavings.set(label, (crateSavings.get(label) ?? 0) + item.logicalBytes);
          for (const [k, sz] of item.inodes) prunedInodes.set(k, sz);
        } else {
          summaryByCategory.incremental.kept += 1;
          for (const [k, sz] of item.inodes) keptInodes.set(k, sz);
        }
      });
    }
  }

  // 3. 兼容旧版 Cargo deps/ 目录
  if (existsSync(depsDir)) {
    const depsGroups = new Map();
    for (const entry of safeReaddir(depsDir)) {
      if (!entry.isFile()) continue;
      const ext = path.extname(entry.name);
      const stem = entry.name.slice(0, entry.name.length - ext.length);
      const match = stem.match(LEGACY_HASH_RE);
      if (!match) continue;
      const groupKey = `${match[1]}${ext}`;
      const fullPath = path.join(depsDir, entry.name);
      const st = safeStat(fullPath);
      if (!st) continue;
      if (!depsGroups.has(groupKey)) depsGroups.set(groupKey, []);
      depsGroups.get(groupKey).push({
        crate: match[1],
        path: fullPath,
        sortMtime: Number(st.mtimeMs),
        size: Number(st.size),
        inode: inodeKey(st),
      });
    }

    for (const items of depsGroups.values()) {
      items.sort((a, b) => b.sortMtime - a.sortMtime);
      items.forEach((item, rank) => {
        const ageMs = Math.max(0, nowMs - item.sortMtime);
        if (shouldPruneItem(rank, ageMs, opts, opts.keep)) {
          filesToRemove.push({ path: item.path, category: 'deps' });
          summaryByCategory.deps.pruned += 1;
          summaryByCategory.deps.bytes += item.size;
          if (item.inode) prunedInodes.set(item.inode, item.size);
        } else {
          summaryByCategory.deps.kept += 1;
          if (item.inode) keptInodes.set(item.inode, item.size);
        }
      });
    }
  }

  // 4. 清理顶层指向已淘汰构建产物的僵尸硬链接（如旧版 questpilot_tauri_lib.lib/.pdb）
  for (const entry of safeReaddir(profileDir)) {
    if (!entry.isFile() || entry.name.startsWith('.')) continue;
    const ext = path.extname(entry.name).toLowerCase();
    if (!ROOT_ARTIFACT_EXTS.has(ext)) continue;
    const fullPath = path.join(profileDir, entry.name);
    const st = safeStat(fullPath);
    if (!st) continue;
    const key = inodeKey(st);
    if (key && prunedInodes.has(key) && !keptInodes.has(key)) {
      filesToRemove.push({ path: fullPath, category: 'rootLinks' });
      summaryByCategory.rootLinks.pruned += 1;
      summaryByCategory.rootLinks.bytes += Number(st.size);
    }
  }

  // 按唯一 inode 统计真实可释放磁盘字节数（排除与保留产物共享的硬链接）
  let uniqueReclaimBytes = 0;
  for (const [k, sz] of prunedInodes) {
    if (!keptInodes.has(k)) {
      uniqueReclaimBytes += sz;
    }
  }

  // 若无法通过 inode 统计（极端文件系统），回退至逻辑累加值
  if (prunedInodes.size === 0 && (dirsToRemove.length > 0 || filesToRemove.length > 0)) {
    uniqueReclaimBytes =
      summaryByCategory.build.bytes +
      summaryByCategory.incremental.bytes +
      summaryByCategory.deps.bytes;
  }

  let uniqueKeptBytes = 0;
  for (const sz of keptInodes.values()) {
    uniqueKeptBytes += sz;
  }

  return {
    profileDir,
    dirsToRemove,
    filesToRemove,
    summaryByCategory,
    crateSavings,
    uniqueReclaimBytes,
    uniqueKeptBytes,
  };
}

// 先校验整个清理计划的入口，执行删除前再核对一次，避免跟随父目录的符号链接或联接点。
function verifyCachePath(targetDir, entryPath) {
  const relative = path.relative(targetDir, entryPath);
  if (
    !relative ||
    relative === '..' ||
    relative.startsWith('..' + path.sep) ||
    path.isAbsolute(relative) ||
    path.relative(entryPath, realpathSync.native(entryPath)) !== ''
  ) {
    throw new Error('缓存路径越界或包含目录链接: ' + entryPath);
  }
}

function removePathSafe(targetDir, targetPath, isDir) {
  try {
    verifyCachePath(targetDir, targetPath);
    const lst = lstatSync(targetPath);
    if (lst.isSymbolicLink()) return { ok: false, reason: 'symlink skipped' };
    rmSync(targetPath, { recursive: isDir, force: true, maxRetries: 2, retryDelay: 80 });
    return { ok: true };
  } catch (err) {
    return { ok: false, reason: err instanceof Error ? err.message : String(err) };
  }
}

function main() {
  let opts;
  try {
    opts = parseArgs(process.argv.slice(2));
  } catch (err) {
    console.error(`[clean-rust-cache] 参数错误: ${err instanceof Error ? err.message : err}`);
    process.exit(1);
  }

  if (opts.help) {
    printHelp();
    return;
  }

  const requestedDir = opts.targetDir
    ? opts.targetDir
    : process.env.CARGO_TARGET_DIR
      ? path.resolve(process.env.CARGO_TARGET_DIR)
      : path.join(rootDir, 'target');

  if (!existsSync(requestedDir)) {
    console.log(`[clean-rust-cache] target 目录不存在，无需清理: ${requestedDir}`);
    return;
  }

  const targetDir = realpathSync.native(requestedDir);
  if (!looksLikeCargoTargetDir(targetDir)) {
    console.error(
      `[clean-rust-cache] 安全中止：目标目录不像有效的 Cargo target 目录: ${targetDir}`,
    );
    process.exit(1);
  }

  const profileDirs = new Set(discoverProfileDirs(targetDir, opts.profiles));
  try {
    for (const dir of profileDirs) {
      verifyCachePath(targetDir, dir);
      for (const category of ['build', 'deps', 'incremental']) {
        const entryPath = path.join(dir, category);
        if (existsSync(entryPath)) verifyCachePath(targetDir, entryPath);
      }
    }
  } catch (err) {
    console.error('[clean-rust-cache] 安全中止：' + err.message);
    process.exitCode = 1;
    return;
  }
  if (profileDirs.size === 0) {
    console.log(`[clean-rust-cache] 未发现可清理的 profile 目录: ${targetDir}`);
    return;
  }

  const nowMs = Date.now();
  const modeLabel = opts.dryRun ? 'DRY-RUN 预览' : '执行清理';
  console.log(
    `[clean-rust-cache] ${modeLabel} | target=${targetDir} | keep=${opts.keep} | keepIncremental=${opts.keepIncremental}`,
  );

  let totalUniqueReclaim = 0;
  let totalUniqueKept = 0;
  let failedCount = 0;

  for (const profileDir of profileDirs) {
    const plan = planProfileCleanup(profileDir, opts, nowMs);
    const relProfile = path.relative(targetDir, profileDir) || profileDir;
    totalUniqueReclaim += plan.uniqueReclaimBytes;
    totalUniqueKept += plan.uniqueKeptBytes;

    console.log(
      `\n[${relProfile}] 预计释放(去重): ${formatBytes(plan.uniqueReclaimBytes)} | 保留热缓存: ${formatBytes(plan.uniqueKeptBytes)}`,
    );
    console.log(
      `  - build 单元: 清理 ${plan.summaryByCategory.build.pruned} 个，保留 ${plan.summaryByCategory.build.kept} 个`,
    );
    console.log(
      `  - incremental: 清理 ${plan.summaryByCategory.incremental.pruned} 个，保留 ${plan.summaryByCategory.incremental.kept} 个`,
    );
    if (plan.summaryByCategory.deps.pruned > 0 || plan.summaryByCategory.deps.kept > 0) {
      console.log(
        `  - legacy deps: 清理 ${plan.summaryByCategory.deps.pruned} 个，保留 ${plan.summaryByCategory.deps.kept} 个`,
      );
    }
    if (plan.summaryByCategory.rootLinks.pruned > 0) {
      console.log(
        `  - 顶层僵尸硬链接: 清理 ${plan.summaryByCategory.rootLinks.pruned} 个 (${formatBytes(plan.summaryByCategory.rootLinks.bytes)})`,
      );
    }

    const topSavings = [...plan.crateSavings.entries()].sort((a, b) => b[1] - a[1]).slice(0, 8);
    if (topSavings.length > 0) {
      console.log('  - 主要清理来源:');
      for (const [name, bytes] of topSavings) {
        console.log(`      ${name}: ${formatBytes(bytes)}`);
      }
    }

    if (!opts.dryRun) {
      for (const fileItem of plan.filesToRemove) {
        const res = removePathSafe(targetDir, fileItem.path, false);
        if (!res.ok) {
          failedCount += 1;
          console.warn(`  [WARN] 跳过文件 ${fileItem.path}: ${res.reason}`);
        }
      }
      for (const dirItem of plan.dirsToRemove) {
        const res = removePathSafe(targetDir, dirItem.path, true);
        if (!res.ok) {
          failedCount += 1;
          console.warn(`  [WARN] 跳过目录 ${dirItem.path}: ${res.reason}`);
        }
      }
    }
  }

  console.log(
    `\n[clean-rust-cache] 汇总 | ${opts.dryRun ? '可释放' : '已释放'}(去重): ${formatBytes(totalUniqueReclaim)} | 保留热缓存: ${formatBytes(totalUniqueKept)}`,
  );

  if (failedCount > 0) {
    console.warn(
      `[clean-rust-cache] 有 ${failedCount} 个条目被占用或跳过（可关闭运行中的程序后重试）`,
    );
  }

  if (!opts.dryRun && opts.compress && process.platform === 'win32') {
    console.log(`[clean-rust-cache] 正在对 ${targetDir} 应用 Windows NTFS 透明压缩...`);
    try {
      execFileSync('compact', ['/c', `/s:${targetDir}`, '/i', '/q'], { stdio: 'inherit' });
    } catch (err) {
      console.warn(
        `[clean-rust-cache] NTFS 压缩未完全成功（不影响编译产物）: ${err instanceof Error ? err.message : err}`,
      );
    }
  }
}

main();
