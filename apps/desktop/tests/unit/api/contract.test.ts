import fs from 'node:fs';
import path from 'node:path';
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

function extractBindingsCommands(source: string): string[] {
  const start = source.indexOf('export const commands = {');
  if (start < 0) throw new Error('Could not find `export const commands = {` in bindings');
  const end = source.indexOf('\n};', start);
  if (end < 0) throw new Error('Could not find closing `};` for `commands` in bindings');
  const block = source.slice(start, end);
  const names: string[] = [];
  for (const match of block.matchAll(/^\s*([a-zA-Z0-9_]+):\s*\(/gm)) {
    names.push(match[1]);
  }
  return names;
}

function extractBindingsErrorCodes(source: string): string[] {
  const match = source.match(/export type ErrorCode\s*=\s*([^;]+);/);
  if (!match) throw new Error('Could not find `export type ErrorCode = ...;` in bindings');
  return [...match[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
}

function readApiSources(dir: string): string {
  const parts: string[] = [];
  for (const entry of fs.readdirSync(dir)) {
    const full = path.join(dir, entry);
    const stat = fs.statSync(full);
    if (stat.isDirectory()) {
      parts.push(readApiSources(full));
    } else if (/\.tsx?$/.test(entry)) {
      parts.push(fs.readFileSync(full, 'utf8'));
    }
  }
  return parts.join('\n');
}

/**
 * 后端导出但当前前端有意未封装为门面的历史/内部命令白名单。
 * - `aiImportQuestionsDirect`: 已被流式解析 `streamParseQuestions` + 预览确认 `createQuestionsBatch` 流程替代。
 */
const INTENTIONALLY_UNWRAPPED_COMMANDS = new Set<string>(['aiImportQuestionsDirect']);

describe('Cross-layer API & metadata contracts', () => {
  const bindingsSource = fs.readFileSync(BINDINGS_PATH, 'utf8');

  it('covers every generated bindings command inside apps/desktop/src/api/', () => {
    const commandNames = extractBindingsCommands(bindingsSource);
    expect(commandNames.length).toBeGreaterThan(50);

    const apiSource = readApiSources(API_DIR);
    const uncovered = commandNames.filter(
      (name) =>
        !INTENTIONALLY_UNWRAPPED_COMMANDS.has(name) && !apiSource.includes(`commands.${name}`),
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
});
