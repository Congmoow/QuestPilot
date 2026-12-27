import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptPath = fileURLToPath(import.meta.url);
const defaultRootDir = path.resolve(path.dirname(scriptPath), '..');
const typescript = createRequire(path.join(defaultRootDir, 'apps', 'desktop', 'package.json'))(
  'typescript',
);

function collectSourceFiles(srcDir) {
  const results = [];
  for (const entry of readdirSync(srcDir)) {
    const full = path.join(srcDir, entry);
    const rel = path.relative(srcDir, full).replace(/\\/g, '/');
    if (rel === 'paraglide' || rel.startsWith('paraglide/')) continue;
    const st = statSync(full);
    if (st.isDirectory()) {
      results.push(...collectSourceFiles(full));
    } else if (/\.(?:cts|mts|ts|tsx)$/.test(entry)) {
      results.push(full);
    }
  }
  return results.sort();
}

function toRel(filePath, srcDir) {
  return path.relative(srcDir, filePath).replace(/\\/g, '/');
}

function isPathInside(parent, child) {
  const relative = path.relative(parent, child);
  return relative === '' || (relative && !relative.startsWith('..') && !path.isAbsolute(relative));
}

function isUnder(rel, prefix) {
  return rel === prefix || rel.startsWith(`${prefix}/`);
}

function isComponentPath(rel) {
  const parts = rel.split('/');
  return (
    isUnder(rel, 'components') ||
    (parts[0] === 'features' && parts.includes('components')) ||
    (parts[0] === 'entities' && parts.includes('components'))
  );
}

function readTypeScriptConfig(tsconfigPath) {
  const readResult = typescript.readConfigFile(tsconfigPath, typescript.sys.readFile);
  if (readResult.error) {
    const message = typescript.flattenDiagnosticMessageText(readResult.error.messageText, '\n');
    throw new Error(`无法读取 ${tsconfigPath}: ${message}`);
  }
  const parsed = typescript.parseJsonConfigFileContent(
    readResult.config,
    typescript.sys,
    path.dirname(tsconfigPath),
    undefined,
    tsconfigPath,
  );
  if (parsed.errors.length > 0) {
    const message = parsed.errors
      .map((error) => typescript.flattenDiagnosticMessageText(error.messageText, '\n'))
      .join('\n');
    throw new Error(`无法解析 ${tsconfigPath}: ${message}`);
  }
  return parsed;
}

function resolveImportSpec(fromFile, spec, compilerOptions) {
  const result = typescript.resolveModuleName(spec, fromFile, compilerOptions, typescript.sys);
  return result.resolvedModule?.resolvedFileName ?? null;
}

function extractImports(filePath, rawSource) {
  const scriptKind = filePath.endsWith('.tsx')
    ? typescript.ScriptKind.TSX
    : typescript.ScriptKind.TS;
  const sourceFile = typescript.createSourceFile(
    filePath,
    rawSource,
    typescript.ScriptTarget.Latest,
    true,
    scriptKind,
  );
  const imports = [];
  const lineNumber = (node) =>
    sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1;
  const allNamedSpecifiersTypeOnly = (bindings) =>
    Boolean(
      bindings &&
      typescript.isNamedImports(bindings) &&
      bindings.elements.length > 0 &&
      bindings.elements.every((element) => element.isTypeOnly),
    );
  const allExportSpecifiersTypeOnly = (elements) =>
    Boolean(elements && elements.length > 0 && elements.every((element) => element.isTypeOnly));

  function visit(node) {
    if (typescript.isImportDeclaration(node)) {
      if (!typescript.isStringLiteral(node.moduleSpecifier)) return;
      const clause = node.importClause;
      const importRecord = {
        spec: node.moduleSpecifier.text,
        line: lineNumber(node),
        isTypeOnly:
          Boolean(clause?.isTypeOnly) ||
          (!clause?.name && allNamedSpecifiersTypeOnly(clause?.namedBindings)),
        clause: clause ? rawSource.slice(clause.getStart(sourceFile), clause.getEnd()) : '',
        namespaceName:
          clause?.namedBindings && typescript.isNamespaceImport(clause.namedBindings)
            ? clause.namedBindings.name.text
            : null,
      };
      imports.push(importRecord);
    } else if (
      typescript.isExportDeclaration(node) &&
      node.moduleSpecifier &&
      typescript.isStringLiteral(node.moduleSpecifier)
    ) {
      imports.push({
        spec: node.moduleSpecifier.text,
        line: lineNumber(node),
        isTypeOnly:
          Boolean(node.isTypeOnly) || allExportSpecifiersTypeOnly(node.exportClause?.elements),
        clause: node.exportClause
          ? rawSource.slice(node.exportClause.getStart(sourceFile), node.exportClause.getEnd())
          : '',
      });
    } else if (
      typescript.isCallExpression(node) &&
      node.expression.kind === typescript.SyntaxKind.ImportKeyword
    ) {
      const argument = node.arguments[0];
      if (
        argument &&
        (typescript.isStringLiteral(argument) ||
          typescript.isNoSubstitutionTemplateLiteral(argument))
      ) {
        imports.push({
          spec: argument.text,
          line: lineNumber(node),
          isTypeOnly: false,
          clause: '',
        });
      }
    }
    typescript.forEachChild(node, visit);
  }

  visit(sourceFile);
  const queryHookPattern =
    /\b(useQuery|useMutation|useQueryClient|useSuspenseQuery|useInfiniteQuery|useQueries)\b/;
  const namespaceNames = new Set(
    imports
      .filter((item) => item.spec === '@tanstack/react-query' && item.namespaceName)
      .map((item) => item.namespaceName),
  );
  if (namespaceNames.size > 0) {
    function visitQueryCalls(node) {
      if (
        typescript.isCallExpression(node) &&
        typescript.isPropertyAccessExpression(node.expression)
      ) {
        const receiver = node.expression.expression;
        const property = node.expression.name.text;
        if (
          typescript.isIdentifier(receiver) &&
          namespaceNames.has(receiver.text) &&
          queryHookPattern.test(property)
        ) {
          for (const item of imports) {
            if (item.namespaceName === receiver.text) item.usesQueryHook = true;
          }
        }
      }
      typescript.forEachChild(node, visitQueryCalls);
    }
    visitQueryCalls(sourceFile);
  }
  return imports;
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
        const signature = rotated.join(' -> ');
        if (!seenSignatures.has(signature)) {
          seenSignatures.add(signature);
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
    if ((color.get(node) ?? WHITE) === WHITE) dfs(node);
  }
  return cycles;
}

export function checkArchitecture({
  rootDir = defaultRootDir,
  srcDir = path.join(rootDir, 'apps', 'desktop', 'src'),
  tsconfigPath = path.join(rootDir, 'apps', 'desktop', 'tsconfig.json'),
} = {}) {
  const normalizedRootDir = path.resolve(rootDir);
  const normalizedSrcDir = path.resolve(srcDir);
  const parsedConfig = readTypeScriptConfig(path.resolve(tsconfigPath));
  const files = collectSourceFiles(normalizedSrcDir);
  const runtimeGraph = new Map();
  const fullGraph = new Map();
  const violations = [];

  for (const file of files) {
    const rel = toRel(file, normalizedSrcDir);
    const raw = readFileSync(file, 'utf8');
    const imports = extractImports(file, raw);
    const runtimeEdges = new Set();
    const allEdges = new Set();

    for (const imp of imports) {
      const { spec, line, isTypeOnly, clause } = imp;

      if (
        spec === '@tauri-apps/api/webview' &&
        !isUnder(rel, 'platform') &&
        rel !== 'lib/desktopRuntime.ts'
      ) {
        violations.push(
          `${rel}:${line}: [platform-isolation] "@tauri-apps/api/webview" must only be imported inside platform/** or lib/desktopRuntime.ts`,
        );
      }

      if (
        spec === '@tanstack/react-query' &&
        isComponentPath(rel) &&
        !isTypeOnly &&
        (/\b(useQuery|useMutation|useQueryClient|useSuspenseQuery|useInfiniteQuery|useQueries)\b/.test(
          clause,
        ) ||
          imp.usesQueryHook)
      ) {
        violations.push(
          `${rel}:${line}: [component-query-isolation] components must not import useQuery/useMutation/useQueryClient directly (extract a hook)`,
        );
      }

      const resolved = resolveImportSpec(file, spec, parsedConfig.options);
      if (!resolved || !isPathInside(normalizedSrcDir, resolved)) continue;
      const targetRel = toRel(resolved, normalizedSrcDir);
      allEdges.add(targetRel);
      if (!isTypeOnly) runtimeEdges.add(targetRel);

      if (isUnder(rel, 'features') && isUnder(targetRel, 'features')) {
        const fromFeature = rel.split('/')[1];
        const toFeature = targetRel.split('/')[1];
        if (fromFeature !== toFeature) {
          violations.push(
            `${rel}:${line}: [cross-feature] "${fromFeature}" must not import from "${toFeature}" (${spec})`,
          );
        }
      }

      if (isComponentPath(rel) && !isTypeOnly && isUnder(targetRel, 'api')) {
        violations.push(
          `${rel}:${line}: [component-api-isolation] components must access api modules through an entity/feature hook (${spec})`,
        );
      }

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
  for (const cycle of runtimeCycles) violations.push(`[runtime-cycle] ${cycle.join(' -> ')}`);
  const totalCycles = findCycles(fullGraph);
  const typeOnlyCycleCount = Math.max(0, totalCycles.length - runtimeCycles.length);
  return {
    ok: violations.length === 0,
    filesScanned: files.length,
    typeOnlyCycleCount,
    runtimeCycles,
    totalCycles,
    violations,
    rootDir: normalizedRootDir,
    srcDir: normalizedSrcDir,
  };
}

function main() {
  try {
    const result = checkArchitecture();
    if (!result.ok) {
      console.error(`[arch:check] FAILED — ${result.violations.length} violation(s) found:`);
      for (const violation of result.violations) console.error(`  ${violation}`);
      process.exitCode = 1;
      return;
    }
    console.log(
      `[arch:check] OK — ${result.filesScanned} files scanned, 0 runtime cycles, ${result.typeOnlyCycleCount} type-only cycles, 0 boundary violations.`,
    );
    if (result.totalCycles.length > 0) {
      console.log('[arch:check] Type-only cycles (non-blocking info):');
      for (const cycle of result.totalCycles) console.log(`  ${cycle.join(' -> ')}`);
    }
  } catch (error) {
    console.error(
      `[arch:check] FAILED — ${error instanceof Error ? error.message : String(error)}`,
    );
    process.exitCode = 1;
  }
}

if (path.resolve(process.argv[1] ?? '') === scriptPath) main();
