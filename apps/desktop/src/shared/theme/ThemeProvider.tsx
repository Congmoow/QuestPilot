import { useCallback, useEffect, useState, type ReactNode } from 'react';
import {
  applyAppearancePreferences,
  DEFAULT_APPEARANCE_PREFERENCES,
  loadAppearancePreferences,
  saveAppearancePreferences,
  type AppearancePreferences,
} from '../../lib/appearance';
import { ThemeContext, type Theme } from './ThemeContext';

const isValidTheme = (value: unknown): value is Theme =>
  value === 'light' || value === 'dark' || value === 'system';

const readStoredTheme = (): Theme => {
  if (typeof window === 'undefined') return 'system';
  try {
    const stored = window.localStorage.getItem('theme');
    if (isValidTheme(stored)) return stored;
  } catch {
    // 忽略受限存储环境
  }
  return 'system';
};

export type ThemeProviderProps = {
  children: ReactNode;
  loadTheme?: () => Promise<string | null | undefined>;
  saveTheme?: (theme: Theme) => Promise<unknown>;
};

export function ThemeProvider({ children, loadTheme, saveTheme }: ThemeProviderProps) {
  const [theme, setThemeState] = useState<Theme>(() => readStoredTheme());
  const [appearance, setAppearance] = useState<AppearancePreferences>(() =>
    loadAppearancePreferences(),
  );
  const [systemDark, setSystemDark] = useState(() =>
    typeof window !== 'undefined'
      ? window.matchMedia('(prefers-color-scheme: dark)').matches
      : false,
  );

  useEffect(() => {
    if (!loadTheme) return;
    let active = true;
    const hydrateTheme = async () => {
      try {
        const savedTheme = await loadTheme();
        if (active && isValidTheme(savedTheme)) {
          setThemeState(savedTheme);
        }
      } catch (error) {
        console.error('加载主题设置失败:', error);
        const stored = readStoredTheme();
        if (active) {
          setThemeState(stored);
        }
      }
    };

    void hydrateTheme();
    return () => {
      active = false;
    };
  }, [loadTheme]);

  const setTheme = useCallback(
    async (newTheme: Theme) => {
      setThemeState(newTheme);
      try {
        window.localStorage.setItem('theme', newTheme);
      } catch {
        // 忽略受限存储环境
      }

      if (!saveTheme) return;
      try {
        await saveTheme(newTheme);
      } catch (error) {
        console.error('保存主题设置失败:', error);
      }
    },
    [saveTheme],
  );

  const updateAppearance = useCallback((patch: Partial<AppearancePreferences>) => {
    setAppearance((prev) => {
      const next = { ...prev, ...patch };
      saveAppearancePreferences(next);
      return next;
    });
  }, []);

  const resetAppearance = useCallback(() => {
    setAppearance(DEFAULT_APPEARANCE_PREFERENCES);
    saveAppearancePreferences(DEFAULT_APPEARANCE_PREFERENCES);
  }, []);

  useEffect(() => {
    applyAppearancePreferences(appearance);
  }, [appearance]);

  useEffect(() => {
    if (typeof window === 'undefined') return;
    const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    const handleChange = (e: MediaQueryListEvent) => {
      setSystemDark(e.matches);
    };

    mediaQuery.addEventListener('change', handleChange);
    return () => mediaQuery.removeEventListener('change', handleChange);
  }, []);

  const resolvedTheme: 'light' | 'dark' =
    theme === 'dark' || (theme === 'system' && systemDark) ? 'dark' : 'light';
  const isDark = resolvedTheme === 'dark';

  useEffect(() => {
    if (typeof document !== 'undefined') {
      document.documentElement.classList.toggle('dark', isDark);
    }
  }, [isDark]);

  return (
    <ThemeContext.Provider
      value={{
        theme,
        resolvedTheme,
        isDark,
        setTheme,
        appearance,
        updateAppearance,
        resetAppearance,
      }}
    >
      {children}
    </ThemeContext.Provider>
  );
}
