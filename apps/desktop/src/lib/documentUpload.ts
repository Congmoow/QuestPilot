/**
 * Word / PDF / Excel 与文本/图片上传共享规则与二进制编码工具。
 * 供题目导入（AI 智能解析、批量导入）与 AI 对话共用，保持扩展名、大小上限与识别逻辑一致。
 */

export const MAX_IMAGE_BYTES = 15 * 1024 * 1024;
export const MAX_TEXT_FILE_BYTES = 2 * 1024 * 1024;
export const MAX_DOCUMENT_BYTES = 30 * 1024 * 1024;

export const IMAGE_EXT_RE = /\.(png|jpe?g|webp|gif|bmp)$/i;
export const OFFICE_PDF_EXT_RE = /\.(docx|doc|pdf|xlsx|xlsm|xls|xlsb|ods)$/i;
export const AI_IMPORT_TEXT_EXT_RE = /\.(md|markdown|txt|json|toml)$/i;
export const BATCH_IMPORT_DOC_EXT_RE = /\.(docx|doc|pdf|xlsx|xlsm|xls|xlsb|ods)$/i;
export const CHAT_TEXT_EXT_RE =
  /\.(md|markdown|txt|json|toml|csv|tsv|py|js|mjs|cjs|ts|tsx|jsx|java|c|cc|cpp|h|hpp|rs|go|sql|html?|css|scss|xml|ya?ml|log|ini|conf|sh|ps1)$/i;

export const AI_IMPORT_FILE_ACCEPT =
  '.docx,.doc,.pdf,.xlsx,.xlsm,.xls,.xlsb,.ods,.md,.markdown,.txt,.json,.toml,.png,.jpg,.jpeg,.webp,.gif,.bmp';

export const CHAT_FILE_ACCEPT =
  '.docx,.doc,.pdf,.xlsx,.xlsm,.xls,.xlsb,.ods,.md,.markdown,.txt,.json,.toml,.csv,.tsv,.py,.js,.ts,.tsx,.jsx,.java,.c,.cpp,.h,.rs,.go,.sql,.html,.css,.xml,.yaml,.yml,.log,.ini,.conf';

export function isImageFileName(name: string): boolean {
  return IMAGE_EXT_RE.test(name);
}

export function isOfficeOrPdfFileName(name: string): boolean {
  return OFFICE_PDF_EXT_RE.test(name);
}

export function isAiImportDocumentOrTextFileName(name: string): boolean {
  return OFFICE_PDF_EXT_RE.test(name) || AI_IMPORT_TEXT_EXT_RE.test(name);
}

export function isBatchImportDocumentPath(path: string): boolean {
  return BATCH_IMPORT_DOC_EXT_RE.test(path);
}

export function isBatchImportSupportedPath(path: string): boolean {
  return /\.csv$/i.test(path) || BATCH_IMPORT_DOC_EXT_RE.test(path);
}

export function isChatTextFile(file: Pick<File, 'name' | 'type'>): boolean {
  return (
    file.type.startsWith('text/') ||
    file.type === 'application/json' ||
    file.type === 'application/xml' ||
    CHAT_TEXT_EXT_RE.test(file.name)
  );
}

export function describeDocumentKind(name: string): string {
  const lower = name.toLowerCase();
  if (lower.endsWith('.pdf')) return 'PDF';
  if (lower.endsWith('.docx') || lower.endsWith('.doc')) return 'Word';
  if (
    lower.endsWith('.xlsx') ||
    lower.endsWith('.xlsm') ||
    lower.endsWith('.xls') ||
    lower.endsWith('.xlsb') ||
    lower.endsWith('.ods')
  ) {
    return 'Excel';
  }
  if (lower.endsWith('.csv')) return 'CSV';
  if (lower.endsWith('.json')) return 'JSON';
  if (lower.endsWith('.toml')) return 'TOML';
  return '文档';
}

/**
 * 将浏览器 File 对象编码为纯 Base64 字符串（不含 `data:...;base64,` 前缀），
 * 通过 FileReader 实现以支持大体积二进制 Word / PDF / Excel 文件而无栈溢出风险。
 */
export function readFileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result !== 'string') {
        reject(new Error('无法读取文件二进制内容'));
        return;
      }
      const commaIdx = reader.result.indexOf(',');
      resolve(commaIdx >= 0 ? reader.result.slice(commaIdx + 1) : reader.result);
    };
    reader.onerror = () => reject(new Error(`读取文件「${file.name}」失败`));
    reader.readAsDataURL(file);
  });
}
