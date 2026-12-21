import { describe, expect, it } from 'vitest';
import type { ErrorCode } from '@questpilot/bindings';
import { ERROR_CODE_MESSAGES, lookupErrorMessage } from '../../../src/shared/i18n/errorMessages';

const ALL_ERROR_CODES: readonly ErrorCode[] = [
  'VALIDATION_FAILED',
  'INVALID_BANK_NAME',
  'INVALID_QUESTION_TYPE',
  'EMPTY_QUESTION_CONTENT',
  'INVALID_OPTIONS',
  'INVALID_ANSWER',
  'BLANK_COUNT_MISMATCH',
  'INVALID_THEME',
  'INVALID_DRAFT',
  'EMPTY_MESSAGES',
  'DEFAULT_PROMPT_PROTECTED',
  'NOT_FOUND',
  'BANK_NOT_FOUND',
  'QUESTION_NOT_FOUND',
  'PROMPT_NOT_FOUND',
  'CHAT_NOT_FOUND',
  'EMPTY_EXPORT',
  'DATABASE_ERROR',
  'DATABASE_CORRUPTED',
  'MIGRATION_FAILED',
  'LEGACY_MIGRATION_REJECTED',
  'SECRET_STORE_UNAVAILABLE',
  'UNAUTHORIZED_PATH',
  'AI_ERROR',
  'IO_ERROR',
  'INTERNAL_ERROR',
];

describe('ERROR_CODE_MESSAGES', () => {
  it('provides non-empty zh-CN and en messages for every ErrorCode', () => {
    expect(Object.keys(ERROR_CODE_MESSAGES).sort()).toEqual([...ALL_ERROR_CODES].sort());
    for (const code of ALL_ERROR_CODES) {
      const zh = lookupErrorMessage(code, 'zh-CN');
      const en = lookupErrorMessage(code, 'en');
      expect(zh && zh.trim().length > 0, `${code} zh-CN should be non-empty`).toBe(true);
      expect(en && en.trim().length > 0, `${code} en should be non-empty`).toBe(true);
    }
  });

  it('returns undefined for unknown error codes', () => {
    expect(lookupErrorMessage('UNKNOWN_SOMETHING', 'zh-CN')).toBeUndefined();
    expect(lookupErrorMessage('toString', 'en')).toBeUndefined();
  });
});
