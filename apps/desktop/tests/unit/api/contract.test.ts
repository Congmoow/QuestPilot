import fs from 'node:fs';
import path from 'node:path';
import * as ts from 'typescript';
import { describe, expect, it } from 'vitest';
import { AI_PROVIDERS } from '../../../src/features/settings/utils/providers';
import { TYPE_LABELS } from '../../../src/lib/questionLabels';
import {
  QUESTION_TYPE_ALIAS_MAP,
  QUESTION_TYPE_LABEL_MAP,
  QUESTION_TYPE_OPTIONS,
  QUESTION_TYPE_ORDER,
  QUESTION_TYPE_SPECS,
} from '../../../src/lib/questionTypes';
import { TYPE_CHART_COLORS, TYPE_CHART_COLORS_DARK } from '../../../src/lib/semanticColors';
import { ERROR_CODE_MESSAGES, lookupErrorMessage } from '../../../src/shared/i18n/errorMessages';
import {
  AI_PROVIDER_CATALOG,
  AI_PROVIDER_INFO,
  getAiName,
  type AiProtocolFamily,
} from '../../../src/shared/providers';

const REPO_ROOT = path.resolve(import.meta.dirname, '../../../../..');
const BINDINGS_PATH = path.join(REPO_ROOT, 'packages', 'bindings', 'src', 'index.ts');
const API_DIR = path.join(REPO_ROOT, 'apps', 'desktop', 'src', 'api');

function createContractProgram(): ts.Program {
  const configPath = path.join(REPO_ROOT, 'apps', 'desktop', 'tsconfig.json');
  const configFile = ts.readConfigFile(configPath, ts.sys.readFile);
  if (configFile.error) throw new Error('Unable to read desktop tsconfig');
  const parsed = ts.parseJsonConfigFileContent(configFile.config, ts.sys, path.dirname(configPath));
  return ts.createProgram([...parsed.fileNames, BINDINGS_PATH], {
    ...parsed.options,
    skipLibCheck: true,
    noEmit: true,
  });
}

function symbolKey(checker: ts.TypeChecker, symbol: ts.Symbol): string {
  const resolved = symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
  return checker.getFullyQualifiedName(resolved);
}

function extractBindingsCommands(program: ts.Program): string[] {
  const checker = program.getTypeChecker();
  const symbol = getBindingsCommandsSymbol(program);
  return checker
    .getPropertiesOfType(checker.getTypeOfSymbolAtLocation(symbol, symbol.valueDeclaration!))
    .map((item) => item.name);
}

function getBindingsCommandsSymbol(program: ts.Program): ts.Symbol {
  const sourceFile = program.getSourceFile(BINDINGS_PATH);
  if (!sourceFile) throw new Error('Could not load generated bindings');
  const declaration = sourceFile.statements
    .flatMap((statement) =>
      ts.isVariableStatement(statement) ? [...statement.declarationList.declarations] : [],
    )
    .find((item) => ts.isIdentifier(item.name) && item.name.text === 'commands');
  if (!declaration) throw new Error('Could not find the generated commands object');
  const symbol = program.getTypeChecker().getSymbolAtLocation(declaration.name);
  if (!symbol) throw new Error('Could not resolve generated commands symbol');
  return symbol;
}

function extractBindingsErrorCodes(source: string): string[] {
  const match = source.match(/export type ErrorCode\s*=\s*([^;]+);/);
  if (!match) throw new Error('Could not find `export type ErrorCode = ...;` in bindings');
  return [...match[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
}

function collectCommandCalls(
  sourceFiles: readonly ts.SourceFile[],
  checker: ts.TypeChecker | null,
  reachableExports: ReadonlySet<string>,
  bindingsCommandsKey: string | null,
): Set<string> {
  const names = new Set<string>();
  for (const sourceFile of sourceFiles) {
    const visit = (node: ts.Node) => {
      if (
        ts.isCallExpression(node) &&
        ts.isPropertyAccessExpression(node.expression) &&
        ts.isIdentifier(node.expression.expression) &&
        node.expression.expression.text === 'commands'
      ) {
        if (
          checker &&
          bindingsCommandsKey &&
          (!checker.getSymbolAtLocation(node.expression.expression) ||
            symbolKey(checker, checker.getSymbolAtLocation(node.expression.expression)!) !==
              bindingsCommandsKey)
        ) {
          ts.forEachChild(node, visit);
          return;
        }
        let current: ts.Node | undefined = node;
        while (current && current !== sourceFile) {
          if (ts.isFunctionDeclaration(current) && current.name) {
            const symbol = checker?.getSymbolAtLocation(current.name);
            if (!checker || (symbol && reachableExports.has(symbolKey(checker, symbol))))
              names.add(node.expression.name.text);
            break;
          }
          if (
            ts.isVariableDeclaration(current) &&
            ts.isIdentifier(current.name) &&
            current.initializer &&
            (ts.isArrowFunction(current.initializer) ||
              ts.isFunctionExpression(current.initializer))
          ) {
            const symbol = checker?.getSymbolAtLocation(current.name);
            if (!checker || (symbol && reachableExports.has(symbolKey(checker, symbol))))
              names.add(node.expression.name.text);
            break;
          }
          current = current.parent;
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sourceFile);
  }
  return names;
}

function collectReachableApiCommandCalls(program: ts.Program): Set<string> {
  const checker = program.getTypeChecker();
  const indexFile = program.getSourceFile(path.join(API_DIR, 'index.ts'));
  if (!indexFile) throw new Error('Could not load API facade');
  const indexSymbol = checker.getSymbolAtLocation(indexFile);
  if (!indexSymbol) throw new Error('Could not resolve API facade symbol');
  const reachableExports = new Set(
    checker.getExportsOfModule(indexSymbol).map((symbol) => symbolKey(checker, symbol)),
  );
  const bindingsCommandsKey = symbolKey(checker, getBindingsCommandsSymbol(program));
  const sourceFiles = program
    .getSourceFiles()
    .filter((sourceFile) =>
      path
        .resolve(sourceFile.fileName)
        .toLowerCase()
        .startsWith(path.resolve(API_DIR).toLowerCase()),
    );
  return collectCommandCalls(sourceFiles, checker, reachableExports, bindingsCommandsKey);
}

function collectSyntheticCommandCalls(source: string, bindingsCommandsKey: string): Set<string> {
  const fileName = path.join(REPO_ROOT, 'synthetic-contract.ts');
  const options: ts.CompilerOptions = {
    target: ts.ScriptTarget.Latest,
    module: ts.ModuleKind.ESNext,
    noEmit: true,
    noLib: true,
    noResolve: true,
  };
  const host = ts.createCompilerHost(options);
  const originalReadFile = host.readFile.bind(host);
  const originalFileExists = host.fileExists.bind(host);
  const originalGetSourceFile = host.getSourceFile.bind(host);
  const sourceFile = ts.createSourceFile(
    fileName,
    source,
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TS,
  );
  host.readFile = (name) =>
    path.resolve(name).toLowerCase() === fileName.toLowerCase() ? source : originalReadFile(name);
  host.fileExists = (name) =>
    path.resolve(name).toLowerCase() === fileName.toLowerCase() || originalFileExists(name);
  host.getSourceFile = (name, languageVersion, onError, shouldCreateNewSourceFile) =>
    path.resolve(name).toLowerCase() === fileName.toLowerCase()
      ? sourceFile
      : originalGetSourceFile(name, languageVersion, onError, shouldCreateNewSourceFile);
  const program = ts.createProgram([fileName], options, host);
  const checker = program.getTypeChecker();
  const moduleSymbol = checker.getSymbolAtLocation(sourceFile);
  if (!moduleSymbol) throw new Error('Could not resolve synthetic module');
  const exports = new Set(
    checker.getExportsOfModule(moduleSymbol).map((symbol) => symbolKey(checker, symbol)),
  );
  return collectCommandCalls([sourceFile], checker, exports, bindingsCommandsKey);
}

/**
 * 后端导出但当前前端有意未封装为门面的历史/内部命令白名单。
 * - `aiImportQuestionsDirect`: 已被流式解析 `streamParseQuestions` + 预览确认 `createQuestionsBatch` 流程替代。
 */
const INTENTIONALLY_UNWRAPPED_COMMANDS = new Set<string>(['aiImportQuestionsDirect']);

describe('Cross-layer API & metadata contracts', () => {
  const bindingsSource = fs.readFileSync(BINDINGS_PATH, 'utf8');
  const contractProgram = createContractProgram();

  it('covers every generated bindings command inside apps/desktop/src/api/', () => {
    const commandNames = extractBindingsCommands(contractProgram);
    expect(commandNames.length).toBeGreaterThan(50);

    const apiCalls = collectReachableApiCommandCalls(contractProgram);
    const uncovered = commandNames.filter(
      (name) => !INTENTIONALLY_UNWRAPPED_COMMANDS.has(name) && !apiCalls.has(name),
    );
    expect(uncovered).toEqual([]);
    for (const allowed of INTENTIONALLY_UNWRAPPED_COMMANDS) {
      expect(
        commandNames,
        `allowlisted command "${allowed}" no longer exists in bindings`,
      ).toContain(allowed);
    }
  });

  it('maps every bindings ErrorCode 1:1 to non-empty zh-CN and en messages', () => {
    const errorCodes = extractBindingsErrorCodes(bindingsSource);
    expect(errorCodes.length).toBeGreaterThan(10);

    expect(Object.keys(ERROR_CODE_MESSAGES).sort()).toEqual([...errorCodes].sort());
    for (const code of errorCodes) {
      const zh = lookupErrorMessage(code, 'zh-CN');
      const en = lookupErrorMessage(code, 'en');
      expect(zh && zh.trim().length > 0, `${code} missing zh-CN message`).toBe(true);
      expect(en && en.trim().length > 0, `${code} missing en message`).toBe(true);
    }
  });

  it('keeps AI_PROVIDER_CATALOG, AI_PROVIDER_INFO, AI_PROVIDERS, and getAiName 100% synced', () => {
    const validProtocols = new Set<AiProtocolFamily>(['openai', 'anthropic', 'gemini']);

    expect(AI_PROVIDER_CATALOG).toHaveLength(15);
    const ids = AI_PROVIDER_CATALOG.map((p) => p.id);
    expect(new Set(ids).size).toBe(AI_PROVIDER_CATALOG.length);

    expect(Object.keys(AI_PROVIDER_INFO).sort()).toEqual([...ids].sort());
    expect(AI_PROVIDERS).toEqual(AI_PROVIDER_CATALOG);

    for (const spec of AI_PROVIDER_CATALOG) {
      expect(validProtocols.has(spec.protocol), `${spec.id} invalid protocol`).toBe(true);
      expect(AI_PROVIDER_INFO[spec.id].name).toBe(spec.chatName);
      expect(getAiName(spec.id, '')).toBe(spec.chatName);
    }
  });

  it('keeps QUESTION_TYPE_SPECS aligned with TYPE_LABELS and chart color palettes', () => {
    const canonicalIds = ['single', 'multiple', 'boolean', 'fill', 'short'];

    expect(QUESTION_TYPE_SPECS).toHaveLength(canonicalIds.length);
    expect(QUESTION_TYPE_ORDER).toEqual(canonicalIds);
    expect(QUESTION_TYPE_OPTIONS.map((o) => o.value)).toEqual(canonicalIds);
    expect(TYPE_LABELS).toEqual(QUESTION_TYPE_LABEL_MAP);
    expect(TYPE_CHART_COLORS).toHaveLength(canonicalIds.length);
    expect(TYPE_CHART_COLORS_DARK).toHaveLength(canonicalIds.length);

    for (const spec of QUESTION_TYPE_SPECS) {
      expect(TYPE_LABELS[spec.id]).toBe(spec.label);
      expect(QUESTION_TYPE_ALIAS_MAP[spec.id]).toBe(spec.id);
      for (const alias of spec.aliases) {
        expect(QUESTION_TYPE_ALIAS_MAP[alias]).toBe(spec.id);
      }
    }
  });

  it('detects only real commands calls and ignores comments, strings, and unrelated properties', () => {
    const bindingsCommandsKey = symbolKey(
      contractProgram.getTypeChecker(),
      getBindingsCommandsSymbol(contractProgram),
    );
    expect([
      ...collectSyntheticCommandCalls(
        `
          const commands = { good: () => undefined };
          const text = "commands.fake()";
          // commands.comment();
          interface ReadonlyHolder { readonly commands: { fake(): void } }
          declare const holder: ReadonlyHolder;
          holder.commands.fake();
          export const good = () => commands.good();
        `,
        bindingsCommandsKey,
      ),
    ]).toEqual([]);
  });

  it('uses the runtime question type schema and options as the contract source', async () => {
    const { QuestionTypeSchema } = await import('../../../src/api/schemas');
    expect(QuestionTypeSchema.options).toEqual(QUESTION_TYPE_ORDER);
    expect(QUESTION_TYPE_OPTIONS.map((option) => option.value)).toEqual(QuestionTypeSchema.options);
  });
});
