import { describe, expect, it } from 'vitest';
import {
  ERROR_CODE_MESSAGES,
  getErrorMessage,
  lookupErrorMessage,
} from '../../../src/shared/i18n/errorMessages';

describe('ERROR_CODE_MESSAGES', () => {
  it('provides non-empty zh-CN and en messages for every ErrorCode', () => {
    const errorCodes = Object.keys(ERROR_CODE_MESSAGES);
    expect(errorCodes.length).toBeGreaterThan(10);
    for (const code of errorCodes) {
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

  it('formats structured errors without exposing backend paths or secrets', () => {
    expect(
      getErrorMessage(
        {
          code: 'DATABASE_ERROR',
          kind: 'Database',
          message: '数据库错误: C:\\Users\\Alice\\questpilot.db (token=secret)',
        },
        '操作失败',
        'zh-CN',
      ),
    ).toBe(ERROR_CODE_MESSAGES.DATABASE_ERROR['zh-CN']);
    expect(
      getErrorMessage(
        { code: 'INVALID_BANK_NAME', kind: 'Validation', message: '题库名称不能包含特殊字符' },
        '操作失败',
        'zh-CN',
      ),
    ).toBe('题库名称不能包含特殊字符');
  });

  it('uses a safe fallback for non-error thrown values', () => {
    expect(getErrorMessage({ details: { secret: 'do-not-show' } }, '保存失败', 'zh-CN')).toBe(
      '保存失败',
    );
    expect(
      getErrorMessage(new Error('https://api.example.com?apiKey=secret'), '请求失败', 'en'),
    ).toBe('请求失败');
  });

  it('never trusts a raw message when the structured kind is missing or unknown', () => {
    expect(
      getErrorMessage(
        { code: 'DATABASE_ERROR', message: '数据库路径 C:\\private\\data.db' },
        '操作失败',
        'zh-CN',
      ),
    ).toBe(ERROR_CODE_MESSAGES.DATABASE_ERROR['zh-CN']);
    expect(
      getErrorMessage(
        { code: 'INVALID_BANK_NAME', kind: 'Unknown', message: '内部字段 abc' },
        '操作失败',
        'zh-CN',
      ),
    ).toBe(ERROR_CODE_MESSAGES.INVALID_BANK_NAME['zh-CN']);
  });

  it('uses the selected locale and rejects mismatched or sensitive validation details', () => {
    expect(
      getErrorMessage(
        { code: 'INVALID_BANK_NAME', kind: 'Validation', message: '题库名称不能包含特殊字符' },
        '操作失败',
        'en',
      ),
    ).toBe(ERROR_CODE_MESSAGES.INVALID_BANK_NAME.en);
    expect(
      getErrorMessage(
        { code: 'DATABASE_ERROR', kind: 'Validation', message: '内部数据库细节' },
        '操作失败',
        'zh-CN',
      ),
    ).toBe(ERROR_CODE_MESSAGES.DATABASE_ERROR['zh-CN']);

    for (const message of [
      '请求失败 sk-abcdefghijklmnop',
      '读取失败 /var/lib/questpilot/data.db',
      '读取失败 \\\\server\\\\share\\\\questpilot.db',
    ]) {
      expect(
        getErrorMessage(
          { code: 'INVALID_BANK_NAME', kind: 'Validation', message },
          '操作失败',
          'zh-CN',
        ),
      ).toBe(ERROR_CODE_MESSAGES.INVALID_BANK_NAME['zh-CN']);
    }
  });
});
