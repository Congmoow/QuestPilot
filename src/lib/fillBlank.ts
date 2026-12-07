/**
 * 填空题空栏匹配正则：
 * - 至少 2 个连续下划线且不在英文标识符内部（避免误判 `user_id` / `__init__`）
 * - 独立空白包裹的单下划线（兼容旧题单 `_` 标记）
 * - 中文全角下划线 `＿+`
 * - 中文全角空括号 `（ ）`
 * - 非函数调用后的英文空括号 `()`（避免误判 `main()` / `foo()`）
 */
export const BLANK_PATTERN =
  /(?<![A-Za-z0-9_])_{2,}(?![A-Za-z0-9_])|(?<=\s)_(?=\s|$)|＿+|（\s*）|(?<![A-Za-z0-9_$])\(\s*\)/g;

export function countFillBlanks(content: unknown): number {
  return (String(content || '').match(BLANK_PATTERN) || []).length;
}

/**
 * 练题时的有效空栏数量：
 * 优先按题干中的空栏标记计数；若历史题干缺少标准标记，则按标准答案的 `|` 分段数兜底（至少 1 个），
 * 避免 0 空位导致不渲染输入框且无法提交的死锁。
 */
export function getEffectiveBlankCount(content: unknown, answer?: unknown): number {
  const fromContent = countFillBlanks(content);
  if (fromContent > 0) return fromContent;
  const fromAnswer = String(answer || '')
    .split('|')
    .map((s) => s.trim())
    .filter(Boolean).length;
  return Math.max(1, fromAnswer);
}
