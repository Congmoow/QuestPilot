import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const srcDir = path.join(rootDir, 'apps', 'desktop', 'src');

function collectSourceFiles(dir) {
  const results = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const rel = path.relative(srcDir, full).replace(/\\/g, '/');
    if (rel === 'paraglide' || rel.startsWith('paraglide/')) continue;
    const st = statSync(full);
    if (st.isDirectory()) {
      results.push(...collectSourceFiles(full));
    } else if (/\.(ts|tsx)$/.test(entry)) {
      results.push(full);
    }
  }
  return results.sort();
}

function stripCommentsPreserveLines(source) {
  let out = '';
  let i = 0;
  let inSingle = false;
  let inDouble = false;
  let inTemplate = false;
  while (i < source.length) {
    const ch = source[i];
    const next = source[i + 1];

    if (inSingle) {
      out += ch;
      if (ch === '\\' && next) {
        out += next;
        i += 2;
        continue;
      }
      if (ch === "'") inSingle = false;
      i += 1;
      continue;
    }
    if (inDouble) {
      out += ch;
      if (ch === '\\' && next) {
        out += next;
        i += 2;
        continue;
      }
      if (ch === '"') inDouble = false;
      i += 1;
      continue;
    }
    if (inTemplate) {
      out += ch;
      if (ch === '\\' && next) {
        out += next;
        i += 2;
        continue;
      }
      if (ch === '`') inTemplate = false;
      i += 1;
      continue;
    }

    if (ch === '/' && next === '/') {
      while (i < source.length && source[i] !== '\n') {
        out += ' ';
        i += 1;
      }
      continue;
    }
    if (ch === '/' && next === '*') {
      out += '  ';
      i += 2;
      while (i < source.length && !(source[i] === '*' && source[i + 1] === '/')) {
        out += source[i] === '\n' ? '\n' : ' ';
        i += 1;
      }
      if (i < source.length) {
        out += '  ';
        i += 2;
      }
      continue;
    }

    if (ch === "'") inSingle = true;
    else if (ch === '"') inDouble = true;
    else if (ch === '`') inTemplate = true;
    out += ch;
    i += 1;
  }
  return out;
}

function lineNumberAt(text, index) {
  let line = 1;
  for (let i = 0; i < index; i += 1) {
    if (text[i] === '\n') line += 1;
  }
  return line;
}

function isNamedSpecifiersAllTypeOnly(clause) {
  const braceMatch = clause.match(/^\s*\{([\s\S]*)\}\s*$/);
  if (!braceMatch) return false;
  const items = braceMatch[1]
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
  if (items.length === 0) return true;
  return items.every((item) => /^type\s+/.test(item));
}

function extractImports(rawSource) {
  const source = stripCommentsPreserveLines(rawSource);
  const imports = [];

  // Static import ... from '...'
  const importFromRe = /\bimport\s+(type\s+)?([\s\S]*?)\s+from\s*['"]([^'"]+)['"]/g;
  for (const m of source.matchAll(importFromRe)) {
    const line = lineNumberAt(source, m.index ?? 0);
    const hasTypeKeyword = Boolean(m[1]);
    const clause = m[2].trim();
    const spec = m[3];
    const isTypeOnly = hasTypeKeyword || isNamedSpecifiersAllTypeOnly(clause);
    imports.push({ spec, line, isTypeOnly, clause, kind: 'import' });
  }

  // Side-effect import '...'
  const sideEffectRe = /(?:^|[\n;])\s*import\s*['"]([^'"]+)['"]/g;
  for (const m of source.matchAll(sideEffectRe)) {
    imports.push({
      spec: m[1],
      line: lineNumberAt(source, m.index ?? 0),
      isTypeOnly: false,
      clause: '',
      kind: 'side-effect',
    });
  }

  // Re-export ... from '...'
  const exportFromRe = /\bexport\s+(type\s+)?([\s\S]*?)\s+from\s*['"]([^'"]+)['"]/g;
  for (const m of source.matchAll(exportFromRe)) {
    const line = lineNumberAt(source, m.index ?? 0);
    const hasTypeKeyword = Boolean(m[1]);
    const clause = m[2].trim();
    const spec = m[3];
    const isTypeOnly = hasTypeKeyword || isNamedSpecifiersAllTypeOnly(clause);
    imports.push({ spec, line, isTypeOnly, clause, kind: 'export' });
  }

  // Dynamic import('...')
  const dynamicImportRe = /\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)/g;
  for (const m of source.matchAll(dynamicImportRe)) {
    imports.push({
      spec: m[1],
      line: lineNumberAt(source, m.index ?? 0),
      isTypeOnly: false,
      clause: '',
      kind: 'dynamic',
    });
  }

  return imports;
}

function resolveRelative(fromFile, spec) {
  const base = path.resolve(path.dirname(fromFile), spec);
  const candidates = [
    base,
    `${base}.ts`,
    `${base}.tsx`,
    path.join(base, 'index.ts'),
    path.join(base, 'index.tsx'),
  ];
  for (const c of candidates) {
    if (existsSync(c) && statSync(c).isFile()) {
      return c;
    }
  }
  return null;
}

function toRel(filePath) {
  return path.relative(srcDir, filePath).replace(/\\/g, '/');
}

function findCycles(adjacency) {
  const WHITE = 0;
  const GRAY = 1;
  const BLACK = 2;
  const color = new Map();
  const stack = [];
  const cycles = [];
  const seenSignatures = new Set();

  function dfs(node) {
    color.set(node, GRAY);
    stack.push(node);

    for (const next of adjacency.get(node) ?? []) {
      const state = color.get(next) ?? WHITE;
      if (state === GRAY) {
        const startIdx = stack.indexOf(next);
        const cycle = stack.slice(startIdx);
        const minNode = [...cycle].sort()[0];
        const minIdx = cycle.indexOf(minNode);
        const rotated = [...cycle.slice(minIdx), ...cycle.slice(0, minIdx)];
        const sig = rotated.join(' -> ');
        if (!seenSignatures.has(sig)) {
          seenSignatures.add(sig);
          cycles.push([...rotated, rotated[0]]);
        }
      } else if (state === WHITE) {
        dfs(next);
      }
    }

    stack.pop();
    color.set(node, BLACK);
  }

  for (const node of [...adjacency.keys()].sort()) {
    if ((color.get(node) ?? WHITE) === WHITE) {
      dfs(node);
    }
  }

  return cycles;
}

const files = collectSourceFiles(srcDir);
const runtimeGraph = new Map();
const fullGraph = new Map();
const violations = [];

const isUnder = (rel, prefix) => rel === prefix || rel.startsWith(`${prefix}/`);

for (const file of files) {
  const rel = toRel(file);
  const raw = readFileSync(file, 'utf8');
  const imports = extractImports(raw);

  const runtimeEdges = new Set();
  const allEdges = new Set();

  for (const imp of imports) {
    const { spec, line, isTypeOnly, clause } = imp;

    // Rule 4: Platform isolation for @tauri-apps/api/webview
    if (
      spec === '@tauri-apps/api/webview' &&
      !isUnder(rel, 'platform') &&
      rel !== 'lib/desktopRuntime.ts'
    ) {
      violations.push(
        `${rel}:${line}: [platform-isolation] "@tauri-apps/api/webview" must only be imported inside platform/** or lib/desktopRuntime.ts`,
      );
    }

    // Rule 5: Component query isolation
    if (
      spec === '@tanstack/react-query' &&
      /(?:^|\/)components\/.+\.tsx$/.test(rel) &&
      !isTypeOnly &&
      /\b(useQuery|useMutation|useQueryClient)\b/.test(clause)
    ) {
      violations.push(
        `${rel}:${line}: [component-query-isolation] components must not import useQuery/useMutation/useQueryClient directly (extract a hook)`,
      );
    }

    if (!spec.startsWith('.')) continue;

    const resolved = resolveRelative(file, spec);
    if (!resolved || !resolved.startsWith(srcDir)) continue;
    const targetRel = toRel(resolved);

    allEdges.add(targetRel);
    if (!isTypeOnly) {
      runtimeEdges.add(targetRel);
    }

    // Rule 2: Zero cross-feature imports
    if (isUnder(rel, 'features') && isUnder(targetRel, 'features')) {
      const fromFeat = rel.split('/')[1];
      const toFeat = targetRel.split('/')[1];
      if (fromFeat !== toFeat) {
        violations.push(
          `${rel}:${line}: [cross-feature] "${fromFeat}" must not import from "${toFeat}" (${spec})`,
        );
      }
    }

    // Rule 3: Strict downward layering
    if (isUnder(rel, 'features')) {
      if (
        isUnder(targetRel, 'app') ||
        isUnder(targetRel, 'pages') ||
        targetRel === 'components/Layout.tsx'
      ) {
        violations.push(
          `${rel}:${line}: [layering] features/** must not import ${targetRel} (${spec})`,
        );
      }
    } else if (isUnder(rel, 'entities')) {
      if (
        isUnder(targetRel, 'features') ||
        isUnder(targetRel, 'pages') ||
        isUnder(targetRel, 'app') ||
        targetRel === 'components/Layout.tsx'
      ) {
        violations.push(
          `${rel}:${line}: [layering] entities/** must not import ${targetRel} (${spec})`,
        );
      }
    } else if (isUnder(rel, 'shared') || isUnder(rel, 'lib') || isUnder(rel, 'types')) {
      if (
        isUnder(targetRel, 'features') ||
        isUnder(targetRel, 'pages') ||
        isUnder(targetRel, 'app') ||
        isUnder(targetRel, 'api') ||
        targetRel === 'components/Layout.tsx'
      ) {
        violations.push(
          `${rel}:${line}: [layering] shared/lib/types must not import ${targetRel} (${spec})`,
        );
      }
    } else if (isUnder(rel, 'components/ui')) {
      if (
        isUnder(targetRel, 'features') ||
        isUnder(targetRel, 'pages') ||
        isUnder(targetRel, 'app')
      ) {
        violations.push(
          `${rel}:${line}: [layering] components/ui/** must not import ${targetRel} (${spec})`,
        );
      }
    }
  }

  runtimeGraph.set(rel, [...runtimeEdges].sort());
  fullGraph.set(rel, [...allEdges].sort());
}

const runtimeCycles = findCycles(runtimeGraph);
for (const cycle of runtimeCycles) {
  violations.push(`[runtime-cycle] ${cycle.join(' -> ')}`);
}

const totalCycles = findCycles(fullGraph);
const typeOnlyCycleCount = Math.max(0, totalCycles.length - runtimeCycles.length);

if (violations.length > 0) {
  console.error(`[arch:check] FAILED — ${violations.length} violation(s) found:`);
  for (const v of violations) {
    console.error(`  ${v}`);
  }
  process.exit(1);
}

console.log(
  `[arch:check] OK — ${files.length} files scanned, 0 runtime cycles, ${typeOnlyCycleCount} type-only cycles, 0 boundary violations.`,
);
if (totalCycles.length > 0) {
  console.log('[arch:check] Type-only cycles (non-blocking info):');
  for (const cycle of totalCycles) {
    console.log(`  ${cycle.join(' -> ')}`);
  }
}
