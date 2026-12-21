const normalizeDateString = (value: unknown): string => {
  if (!value) return '';
  const s = String(value).trim();
  return s.includes('T') ? s : s.replace(' ', 'T');
};

export const parseUtcDate = (value: unknown): Date | null => {
  const s = normalizeDateString(value);
  if (!s) return null;
  const iso = /Z$|[+-]\d\d:\d\d$/.test(s) ? s : `${s}Z`;
  const d = new Date(iso);
  return Number.isFinite(d.getTime()) ? d : null;
};

export const formatOperationTime = (value: unknown): string => {
  const d = parseUtcDate(value);
  if (!d) return '';
  return d.toLocaleString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
};
