import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../clean-rust-cache.mjs', import.meta.url));

function fixture(t) {
  const root = mkdtempSync(path.join(tmpdir(), 'qp-cache-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const target = path.join(root, 'target');
  mkdirSync(target);
  writeFileSync(path.join(target, '.rustc_info.json'), '{}');
  const run = (...args) =>
    spawnSync(process.execPath, [script, '--target-dir', target, ...args], { encoding: 'utf8' });
  return { target, root, run };
}

function createArtifacts(profile) {
  const dir = path.join(profile, 'deps');
  mkdirSync(dir, { recursive: true });
  const old = path.join(dir, 'libsample-0000000000000001.rlib');
  const current = path.join(dir, 'libsample-0000000000000002.rlib');
  writeFileSync(old, 'old');
  utimesSync(old, 10, 10);
  writeFileSync(current, 'current');
  return { old, current };
}

test('指定 profile 不能通过上级目录访问其他缓存', (t) => {
  const { root, run } = fixture(t);
  const { old } = createArtifacts(path.join(root, 'outside'));
  for (const name of ['../outside', '..\\outside', 'debug/../../outside', '.', '']) {
    const result = run('--dry-run', '--profile', name);
    assert.equal(result.status, 1, result.stdout);
    assert.match(result.stderr, /--profile/);
  }
  assert.ok(existsSync(old));
});

test('预览和清理均不得沿 profile 或 deps 的目录链接写到 target 之外', (t) => {
  const { root, target, run } = fixture(t);
  const outside = path.join(root, 'outside');
  const { old } = createArtifacts(outside);
  symlinkSync(outside, path.join(target, 'debug'), 'junction');
  mkdirSync(path.join(target, 'release'));
  symlinkSync(path.join(outside, 'deps'), path.join(target, 'release', 'deps'), 'junction');
  for (const profile of ['debug', 'release']) {
    const result = run('--dry-run', '--profile', profile);
    assert.equal(result.status, 1, result.stdout);
    assert.match(result.stderr, /安全中止/);
  }
  const result = run();
  assert.equal(result.status, 1, result.stdout);
  assert.ok(existsSync(old));
});

test('允许交叉构建的嵌套 profile，预览不删除，执行时保留新副本及其他 profile', (t) => {
  const { target, run } = fixture(t);
  const profile = 'aarch64-pc-windows-msvc/debug';
  const { old, current } = createArtifacts(path.join(target, profile));
  const other = createArtifacts(path.join(target, 'debug'));
  const preview = run('--profile', profile, '--dry-run');
  assert.equal(preview.status, 0, preview.stderr);
  assert.match(preview.stdout, /legacy deps: 清理 1 个，保留 1 个/);
  assert.ok(existsSync(old));
  const result = run('--profile', profile);
  assert.equal(result.status, 0, result.stderr);
  assert.ok(!existsSync(old));
  assert.ok(existsSync(current));
  assert.ok(existsSync(other.old));
});
