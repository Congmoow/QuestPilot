import type { ErrorCode } from '@questpilot/bindings';

export type LocalizedErrorMessage = {
  'zh-CN': string;
  en: string;
};

type ErrorLike = {
  code?: unknown;
  kind?: unknown;
  message?: unknown;
};

const SENSITIVE_MESSAGE_RE =
  /(?:api[_-]?key|authorization|bearer\s|token\s*[=:]|secret\s*[=:]|password\s*[=:]|[a-z]:[\\/]|data:image\/|\bsk-[a-z0-9_-]{8,}\b|(?:^|[\s(])(?:\\\\|\/)[^\s]+)/i;

const SAFE_BUSINESS_CODE_KINDS: Record<string, string> = {
  VALIDATION_FAILED: 'Validation',
  INVALID_BANK_NAME: 'Validation',
  INVALID_QUESTION_TYPE: 'Validation',
  EMPTY_QUESTION_CONTENT: 'Validation',
  INVALID_OPTIONS: 'Validation',
  INVALID_ANSWER: 'Validation',
  BLANK_COUNT_MISMATCH: 'Validation',
  INVALID_THEME: 'Validation',
  INVALID_DRAFT: 'Validation',
  EMPTY_MESSAGES: 'Validation',
  NOT_FOUND: 'NotFound',
  BANK_NOT_FOUND: 'NotFound',
  QUESTION_NOT_FOUND: 'NotFound',
  PROMPT_NOT_FOUND: 'NotFound',
  CHAT_NOT_FOUND: 'NotFound',
  DEFAULT_PROMPT_PROTECTED: 'Conflict',
};

const isSafeDisplayMessage = (value: unknown): value is string => {
  if (typeof value !== 'string') return false;
  const message = value.trim();
  return message.length > 0 && message.length <= 240 && !SENSITIVE_MESSAGE_RE.test(message);
};

/**
 * 后端 `ErrorCode` 的穷举式多语言提示表。
 * 使用 `Record<ErrorCode, ...>` 确保后端新增错误码时前端编译期立即可见。
 */
export const ERROR_CODE_MESSAGES: Record<ErrorCode, LocalizedErrorMessage> = {
  VALIDATION_FAILED: {
    'zh-CN': '输入参数校验失败，请检查填写内容。',
    en: 'Validation failed. Please check your input.',
  },
  INVALID_BANK_NAME: {
    'zh-CN': '题库名称无效，请输入合法名称。',
    en: 'Invalid question bank name.',
  },
  INVALID_QUESTION_TYPE: {
    'zh-CN': '题目类型不受支持。',
    en: 'Unsupported question type.',
  },
  EMPTY_QUESTION_CONTENT: {
    'zh-CN': '题干内容不能为空。',
    en: 'Question content cannot be empty.',
  },
  INVALID_OPTIONS: {
    'zh-CN': '选择题选项格式无效或数量不足。',
    en: 'Invalid or insufficient options for this question.',
  },
  INVALID_ANSWER: {
    'zh-CN': '答案格式无效，请检查后重试。',
    en: 'Invalid answer format. Please check and try again.',
  },
  BLANK_COUNT_MISMATCH: {
    'zh-CN': '填空题空位数量与答案数量不匹配。',
    en: 'The number of blanks does not match the number of answers.',
  },
  INVALID_THEME: {
    'zh-CN': '不支持的主题设置值。',
    en: 'Invalid theme setting.',
  },
  INVALID_DRAFT: {
    'zh-CN': '草稿数据格式无效。',
    en: 'Invalid draft data.',
  },
  EMPTY_MESSAGES: {
    'zh-CN': '对话消息不能为空。',
    en: 'Messages cannot be empty.',
  },
  DEFAULT_PROMPT_PROTECTED: {
    'zh-CN': '系统默认提示词受保护，无法删除或破坏。',
    en: 'Default prompt is protected and cannot be deleted.',
  },
  NOT_FOUND: {
    'zh-CN': '请求的资源不存在。',
    en: 'The requested resource was not found.',
  },
  BANK_NOT_FOUND: {
    'zh-CN': '未找到指定的题库。',
    en: 'Question bank not found.',
  },
  QUESTION_NOT_FOUND: {
    'zh-CN': '未找到指定的题目。',
    en: 'Question not found.',
  },
  PROMPT_NOT_FOUND: {
    'zh-CN': '未找到指定的提示词。',
    en: 'Prompt not found.',
  },
  CHAT_NOT_FOUND: {
    'zh-CN': '未找到指定的对话记录。',
    en: 'Chat thread not found.',
  },
  EMPTY_EXPORT: {
    'zh-CN': '当前没有可导出的题目内容。',
    en: 'There are no items to export.',
  },
  DATABASE_ERROR: {
    'zh-CN': '本地数据库读写失败，请稍后重试。',
    en: 'Local database operation failed. Please try again.',
  },
  DATABASE_CORRUPTED: {
    'zh-CN': '本地数据库文件可能已损坏，请检查备份或执行修复。',
    en: 'Local database appears corrupted. Please check backups.',
  },
  MIGRATION_FAILED: {
    'zh-CN': '数据库迁移失败，请检查数据目录状态。',
    en: 'Database migration failed. Please check your data directory.',
  },
  LEGACY_MIGRATION_REJECTED: {
    'zh-CN': '旧版数据迁移被拒绝，请确认源数据合法。',
    en: 'Legacy data migration was rejected.',
  },
  SECRET_STORE_UNAVAILABLE: {
    'zh-CN': '系统密钥存储不可用，无法安全保存或读取 API Key。',
    en: 'System secret store is unavailable.',
  },
  UNAUTHORIZED_PATH: {
    'zh-CN': '文件路径未获授权访问。',
    en: 'Access to this file path is not authorized.',
  },
  AI_ERROR: {
    'zh-CN': 'AI 服务请求失败，请检查网络或 API 配置。',
    en: 'AI service request failed. Please check network or API settings.',
  },
  IO_ERROR: {
    'zh-CN': '本地操作失败，请检查设置或稍后重试。',
    en: 'Local operation failed. Please check your settings or try again.',
  },
  INTERNAL_ERROR: {
    'zh-CN': '内部错误，请稍后重试。',
    en: 'An internal error occurred. Please try again.',
  },
};

export function lookupErrorMessage(code: string, locale: 'zh-CN' | 'en'): string | undefined {
  if (Object.prototype.hasOwnProperty.call(ERROR_CODE_MESSAGES, code)) {
    return ERROR_CODE_MESSAGES[code as ErrorCode][locale];
  }
  return undefined;
}

/**
 * 将 IPC、浏览器桥和原生 Error 统一转换为可直接展示的安全文案。
 * 结构化错误优先使用错误码映射，避免把路径、密钥或上游响应细节泄漏到 UI。
 */
export function getErrorMessage(
  error: unknown,
  fallback: string,
  locale: 'zh-CN' | 'en' = 'zh-CN',
): string {
  if (error && typeof error === 'object') {
    const candidate = error as ErrorLike;
    const code = typeof candidate.code === 'string' ? candidate.code : '';
    const mapped = code ? lookupErrorMessage(code, locale) : undefined;
    const kind = typeof candidate.kind === 'string' ? candidate.kind : '';
    if (mapped) {
      if (
        locale === 'zh-CN' &&
        SAFE_BUSINESS_CODE_KINDS[code] === kind &&
        isSafeDisplayMessage(candidate.message)
      ) {
        return candidate.message.trim();
      }
      return mapped;
    }
    if (locale === 'zh-CN' && kind === 'Validation' && isSafeDisplayMessage(candidate.message)) {
      return candidate.message.trim();
    }
  }

  if (error instanceof Error && isSafeDisplayMessage(error.message)) {
    return error.message.trim();
  }
  return fallback;
}
