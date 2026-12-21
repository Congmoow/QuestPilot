import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from 'react';
import {
  baseLocale,
  overwriteGetLocale,
  setLocale as setParaglideLocale,
} from '../../paraglide/runtime';
import * as m from '../../paraglide/messages';

export type LocaleCode = 'zh-CN' | 'en';

const LOCALE_STORAGE_KEY = 'questpilot_locale';

let currentRuntimeLocale: LocaleCode = baseLocale;
overwriteGetLocale(() => currentRuntimeLocale);

const isSupportedLocale = (value: unknown): value is LocaleCode =>
  value === 'zh-CN' || value === 'en';

export function detectSystemLocale(): LocaleCode {
  if (typeof navigator === 'undefined') return baseLocale;
  return navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en';
}

function readInitialLocale(): LocaleCode {
  if (typeof window === 'undefined') return baseLocale;
  try {
    const stored = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (isSupportedLocale(stored)) {
      return stored;
    }
  } catch {
    // 忽略受限存储环境
  }
  return baseLocale;
}

function syncRuntimeLocale(next: LocaleCode) {
  currentRuntimeLocale = next;
  try {
    setParaglideLocale(next, { reload: false });
  } catch {
    // 非浏览器环境安全回退
  }
  if (typeof document !== 'undefined') {
    document.documentElement.lang = next;
  }
}

type MessageFn<I = Record<string, never>> = (
  inputs?: I,
  options?: { locale?: LocaleCode },
) => string;

type TranslateFn = <I = Record<string, never>>(fn: MessageFn<I>, inputs?: I) => string;

type LocaleContextValue = {
  locale: LocaleCode;
  setLocale: (next: LocaleCode) => Promise<void>;
  t: TranslateFn;
};

const LocaleContext = createContext<LocaleContextValue>({
  locale: baseLocale,
  setLocale: async () => {},
  t: (fn, inputs) => fn(inputs, { locale: baseLocale }),
});

export type LocaleProviderProps = {
  children: ReactNode;
  loadLocale?: () => Promise<LocaleCode>;
  saveLocale?: (locale: LocaleCode) => Promise<unknown>;
};

export function LocaleProvider({ children, loadLocale, saveLocale }: LocaleProviderProps) {
  const [locale, setLocaleState] = useState<LocaleCode>(() => {
    const initial = readInitialLocale();
    syncRuntimeLocale(initial);
    return initial;
  });

  useEffect(() => {
    if (!loadLocale) return;
    let active = true;
    const hydrateLocale = async () => {
      try {
        const storedInLocal =
          typeof window !== 'undefined' ? window.localStorage.getItem(LOCALE_STORAGE_KEY) : null;
        if (isSupportedLocale(storedInLocal)) {
          return;
        }
        const saved = await loadLocale();
        if (active && isSupportedLocale(saved)) {
          syncRuntimeLocale(saved);
          setLocaleState(saved);
        }
      } catch {
        // 首次启动或 mock 未提供 locale 时保留默认语言
      }
    };
    void hydrateLocale();
    return () => {
      active = false;
    };
  }, [loadLocale]);

  const setLocale = useCallback(
    async (next: LocaleCode) => {
      syncRuntimeLocale(next);
      setLocaleState(next);
      try {
        window.localStorage.setItem(LOCALE_STORAGE_KEY, next);
      } catch {
        // 忽略
      }
      if (!saveLocale) return;
      try {
        await saveLocale(next);
      } catch (error) {
        console.warn('保存语言设置失败:', error);
      }
    },
    [saveLocale],
  );

  const t = useCallback<TranslateFn>((fn, inputs) => fn(inputs, { locale }), [locale]);

  return (
    <LocaleContext.Provider value={{ locale, setLocale, t }}>{children}</LocaleContext.Provider>
  );
}

export function useLocale() {
  return useContext(LocaleContext);
}

/**
 * 将 Rust 后端返回的结构化 `AppError` 翻译为当前语言的友好提示。
 */
export function translateAppError(error: unknown, fallback?: string): string {
  if (error && typeof error === 'object' && 'code' in error) {
    const code = String((error as { code?: unknown }).code);
    const message =
      'message' in error && typeof (error as { message?: unknown }).message === 'string'
        ? (error as { message: string }).message
        : '';
    if (message) return message;
    if (code.includes('DATABASE')) return m.error_database();
    if (code.includes('VALIDATION') || code.includes('INVALID')) return m.error_validation();
    if (code.includes('AI') || code.includes('NETWORK')) return m.error_network();
  }
  if (error instanceof Error && error.message) {
    return error.message;
  }
  return fallback ?? m.error_database();
}
