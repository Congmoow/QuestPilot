import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import assert from 'node:assert/strict';
import { checkArchitecture } from '../check-arch-boundaries.mjs';
import { checkRustArchitecture } from '../check-rust-arch.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

function createFrontendFixture(files) {
  const root = mkdtempSync(path.join(tmpdir(), 'questpilot-arch-'));
  const src = path.join(root, 'src');
  for (const [relativePath, content] of Object.entries(files)) {
    const target = path.join(src, relativePath);
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, content, 'utf8');
  }
  writeFileSync(
    path.join(root, 'tsconfig.json'),
    JSON.stringify({ compilerOptions: { paths: { '@/*': ['./src/*'] } } }),
    'utf8',
  );
  return { root, src };
}

test('frontend gate resolves aliases, type imports, re-exports and static template imports', () => {
  const fixture = createFrontendFixture({
    'features/page.ts': `import type { Shared } from '@/shared/types';
export type { Shared } from '@/shared/types';
export const load = () => import(\`@/shared/types\`);`,
    'shared/types.ts': 'export type Shared = { value: string };',
  });
  try {
    const result = checkArchitecture({
      rootDir: fixture.root,
      srcDir: fixture.src,
      tsconfigPath: path.join(fixture.root, 'tsconfig.json'),
    });
    assert.equal(result.ok, true, result.violations.join('\n'));
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('frontend gate rejects alias cross-feature edges and component API imports', () => {
  const fixture = createFrontendFixture({
    'features/one.ts': `import { value } from '@/features/two';
export { value as renamed } from '@/features/two';
export const load = () => import(\`@/features/two\`);`,
    'features/two.ts': 'export const value = 1;',
    'components/Media.tsx': "import api from '@/api'; export default api;",
    'api/index.ts': 'export default {};',
  });
  try {
    const result = checkArchitecture({
      rootDir: fixture.root,
      srcDir: fixture.src,
      tsconfigPath: path.join(fixture.root, 'tsconfig.json'),
    });
    assert.equal(result.ok, false);
    assert.match(result.violations.join('\n'), /cross-feature/);
    assert.match(result.violations.join('\n'), /component-api-isolation/);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('frontend gate treats a default plus type-only named import as runtime API access', () => {
  const fixture = createFrontendFixture({
    'features/example/components/Mixed.tsx':
      "import api, { type ApiConfig } from '@/api';\nexport const value: ApiConfig = api;",
    'api/index.ts': 'const api = {}; export default api; export type ApiConfig = object;',
  });
  try {
    const result = checkArchitecture({
      rootDir: fixture.root,
      srcDir: fixture.src,
      tsconfigPath: path.join(fixture.root, 'tsconfig.json'),
    });
    assert.equal(result.ok, false);
    assert.match(result.violations.join('\n'), /component-api-isolation/);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('frontend gate catches React Query namespace and expanded hook calls', () => {
  const fixture = createFrontendFixture({
    'features/example/components/Queries.tsx': `
      import * as rq from '@tanstack/react-query';
      import { useInfiniteQuery, useQueries } from '@tanstack/react-query';
      export function Queries() {
        rq.useSuspenseQuery({ queryKey: ['one'], queryFn: async () => 1 });
        useInfiniteQuery({ queryKey: ['two'], queryFn: async () => ({}) });
        useQueries({ queries: [] });
        return null;
      }
    `,
  });
  try {
    const result = checkArchitecture({
      rootDir: fixture.root,
      srcDir: fixture.src,
      tsconfigPath: path.join(fixture.root, 'tsconfig.json'),
    });
    assert.equal(result.ok, false);
    const violations = result.violations.join('\n');
    assert.equal((violations.match(/component-query-isolation/g) ?? []).length, 2);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('frontend gate detects an alias dynamic-import runtime cycle', () => {
  const fixture = createFrontendFixture({
    'shared/one.ts': "export const load = () => import('@/shared/two');",
    'shared/two.ts': "import '@/shared/one'; export const value = 1;",
  });
  try {
    const result = checkArchitecture({
      rootDir: fixture.root,
      srcDir: fixture.src,
      tsconfigPath: path.join(fixture.root, 'tsconfig.json'),
    });
    assert.equal(result.ok, false);
    assert.match(result.violations.join('\n'), /runtime-cycle/);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('Rust gate rejects renamed forbidden dependencies from cargo metadata', () => {
  const rawMetadata = execFileSync(
    'cargo',
    [
      'metadata',
      '--no-deps',
      '--locked',
      '--format-version',
      '1',
      '--manifest-path',
      path.join(repoRoot, 'Cargo.toml'),
    ],
    { cwd: repoRoot, encoding: 'utf8' },
  );
  const metadata = JSON.parse(rawMetadata.replace(/^\uFEFF/, ''));
  const ingest = metadata.packages.find((pkg) => pkg.name === 'qp-ingest');
  assert.ok(ingest);
  const inverseMetadata = structuredClone(metadata);
  const inverseIngest = inverseMetadata.packages.find((pkg) => pkg.name === 'qp-ingest');
  inverseIngest.dependencies = [
    ...inverseIngest.dependencies,
    { name: 'db', rename: 'sqlx', kind: null },
  ];
  const inverseResult = checkRustArchitecture({
    rootDir: repoRoot,
    cargoMetadata: inverseMetadata,
  });
  assert.equal(inverseResult.checks.find((check) => check.name === 'qp-ingest-no-sqlx')?.ok, true);
  ingest.dependencies = [...ingest.dependencies, { name: 'sqlx', rename: 'db', kind: null }];
  const result = checkRustArchitecture({ rootDir: repoRoot, cargoMetadata: metadata });
  assert.equal(result.ok, false);
  assert.match(result.violations.join('\n'), /qp-ingest-no-sqlx/);

  const cfgMetadata = structuredClone(metadata);
  const domain = cfgMetadata.packages.find((pkg) => pkg.name === 'qp-domain');
  domain.dependencies = [
    ...domain.dependencies,
    { name: 'qp-store', kind: null, target: 'cfg(windows)' },
  ];
  const cfgResult = checkRustArchitecture({ rootDir: repoRoot, cargoMetadata: cfgMetadata });
  assert.match(cfgResult.violations.join('\n'), /qp-domain-zero-io/);
});

test('Rust gate catches multiline host port access and inline HTTP builders', () => {
  const fixtureRoot = mkdtempSync(path.join(tmpdir(), 'questpilot-rust-host-'));
  const hostDir = path.join(fixtureRoot, 'src');
  const statePath = path.join(hostDir, 'state.rs');
  const devBridgePath = path.join(hostDir, 'nested', 'dev_bridge.rs');
  const builderPath = path.join(hostDir, 'builder.rs');
  mkdirSync(path.dirname(devBridgePath), { recursive: true });
  writeFileSync(
    statePath,
    `fn assemble(store: Store, services: Services) {
  let _ = AppServices::from_ports(
    store.ports(),
    services,
  );
  let _ = store.ports()
    .settings;
}`,
    'utf8',
  );
  writeFileSync(
    devBridgePath,
    `fn bypass(store: Store) {
  let _ = store
    .ports();
}`,
    'utf8',
  );
  writeFileSync(
    builderPath,
    `fn build_client() {
  let _ = reqwest::Client::builder()
    .build();
}`,
    'utf8',
  );
  try {
    const metadata = JSON.parse(
      execFileSync(
        'cargo',
        [
          'metadata',
          '--no-deps',
          '--locked',
          '--format-version',
          '1',
          '--manifest-path',
          path.join(repoRoot, 'Cargo.toml'),
        ],
        { cwd: repoRoot, encoding: 'utf8' },
      ).replace(/^\uFEFF/, ''),
    );
    const result = checkRustArchitecture({
      rootDir: repoRoot,
      cargoMetadata: metadata,
      hostDir,
      statePath,
    });
    const output = result.violations.join('\n');
    assert.match(output, /state-ports-access/);
    assert.match(output, /ports\(/);
    assert.match(output, /client builders outside http_client\.rs/);
  } finally {
    rmSync(fixtureRoot, { recursive: true, force: true });
  }
});
