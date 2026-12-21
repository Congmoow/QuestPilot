import type { ErrorCode } from '@questpilot/bindings';

export type LocalizedErrorMessage = {
  'zh-CN': string;
  en: string;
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
    'zh-CN': '文件读写失败，请检查权限或磁盘空间。',
    en: 'File I/O error. Please check permissions and disk space.',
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
