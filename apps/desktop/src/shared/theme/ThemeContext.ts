import React, { useContext, useEffect, useState, type RefObject } from 'react';
import { DEFAULT_APPEARANCE_PREFERENCES, type AppearancePreferences } from '../../lib/appearance';
import type { SettingsTabId } from '../../features/settings/components/SettingsDialog';

export type Theme = 'light' | 'dark' | 'system';

export type ThemeContextValue = {
  theme: Theme;
  resolvedTheme: 'light' | 'dark';
  setTheme: (t: Theme) => void;
  appearance: AppearancePreferences;
  updateAppearance: (patch: Partial<AppearancePreferences>) => void;
  resetAppearance: () => void;
  openSettings: (tab?: SettingsTabId) => void;
  openUpdateDialog: () => void;
};

export const ThemeContext = React.createContext<ThemeContextValue>({
  theme: 'system',
  resolvedTheme: 'light',
  setTheme: () => {},
  appearance: DEFAULT_APPEARANCE_PREFERENCES,
  updateAppearance: () => {},
  resetAppearance: () => {},
  openSettings: () => {},
  openUpdateDialog: () => {},
});

export const ScrollContainerContext = React.createContext<RefObject<HTMLDivElement | null>>({
  current: null,
});

/**
 * 结合 ThemeContext 与 `<html class="dark">` 真实 DOM 状态返回暗色模式布尔值，
 * 避免开发态热更新或异步主题切换时 Canvas 图表与页面主题失步。
 */
export function useIsDarkTheme(): boolean {
  const { resolvedTheme } = useContext(ThemeContext);
  const [domDark, setDomDark] = useState<boolean>(() =>
    typeof document !== 'undefined' ? document.documentElement.classList.contains('dark') : false,
  );

  useEffect(() => {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    const sync = () => {
      setDomDark(root.classList.contains('dark'));
    };
    sync();

    const observer = new MutationObserver(sync);
    observer.observe(root, { attributes: true, attributeFilter: ['class'] });
    return () => observer.disconnect();
  }, [resolvedTheme]);

  return resolvedTheme === 'dark' || domDark;
}
