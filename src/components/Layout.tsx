import React, { useState, useEffect, useCallback, useRef, type FC } from 'react';
import { Outlet, NavLink, useLocation } from 'react-router-dom';
import { PanelLeftClose, PanelLeftOpen, Search } from 'lucide-react';
import { cn } from '../lib/utils';
import {
  applyAppearancePreferences,
  DEFAULT_APPEARANCE_PREFERENCES,
  loadAppearancePreferences,
  saveAppearancePreferences,
  type AppearancePreferences,
} from '../lib/appearance';
import { getTheme, setTheme as setThemeApi } from '../api';
import {
  SidebarAiChatIcon,
  SidebarAiImportIcon,
  SidebarDashboardIcon,
  SidebarPracticeIcon,
  SidebarQuestionBankIcon,
  SidebarSettingsIcon,
  SidebarWrongBookIcon,
} from './SidebarIcons';
import { CommandPalette } from './ui';
import SettingsDialog, { type SettingsTabId } from '../features/settings/components/SettingsDialog';

type Theme = 'light' | 'dark' | 'system';

type ThemeContextValue = {
  theme: Theme;
  resolvedTheme: 'light' | 'dark';
  setTheme: (t: Theme) => void;
  appearance: AppearancePreferences;
  updateAppearance: (patch: Partial<AppearancePreferences>) => void;
  resetAppearance: () => void;
  openSettings: (tab?: SettingsTabId) => void;
};

export const ThemeContext = React.createContext<ThemeContextValue>({
  theme: 'system',
  resolvedTheme: 'light',
  setTheme: () => {},
  appearance: DEFAULT_APPEARANCE_PREFERENCES,
  updateAppearance: () => {},
  resetAppearance: () => {},
  openSettings: () => {},
});

const SIDEBAR_COLLAPSE_WIDTH = 1040;

const Layout: FC = () => {
  const location = useLocation();
  const [isSidebarOpen, setIsSidebarOpen] = useState(() =>
    typeof window !== 'undefined' ? window.innerWidth >= SIDEBAR_COLLAPSE_WIDTH : true,
  );
  const wasCompactRef = useRef(
    typeof window !== 'undefined' ? window.innerWidth < SIDEBAR_COLLAPSE_WIDTH : false,
  );
  const [theme, setThemeState] = useState<Theme>('system');
  const [appearance, setAppearance] = useState<AppearancePreferences>(() =>
    loadAppearancePreferences(),
  );
  const [systemDark, setSystemDark] = useState(() =>
    typeof window !== 'undefined'
      ? window.matchMedia('(prefers-color-scheme: dark)').matches
      : false,
  );
  const [commandOpen, setCommandOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTabId>('appearance');

  const openSettings = useCallback((tab: SettingsTabId = 'appearance') => {
    setSettingsTab(tab);
    setSettingsOpen(true);
  }, []);

  // 仅在跨越断点宽度时自动调整侧边栏，避免拖拽窗口高度或微调时覆盖用户的手动折叠状态
  useEffect(() => {
    const handleResize = () => {
      const isCompact = window.innerWidth < SIDEBAR_COLLAPSE_WIDTH;
      if (isCompact !== wasCompactRef.current) {
        wasCompactRef.current = isCompact;
        setIsSidebarOpen(!isCompact);
      }
    };

    window.addEventListener('resize', handleResize);
    return () => window.removeEventListener('resize', handleResize);
  }, []);

  // 从数据库读取主题设置
  useEffect(() => {
    const loadTheme = async () => {
      try {
        const savedTheme = await getTheme();
        if (savedTheme === 'light' || savedTheme === 'dark' || savedTheme === 'system') {
          setThemeState(savedTheme);
        }
      } catch (error) {
        console.error('加载主题设置失败:', error);
        const stored = localStorage.getItem('theme');
        if (stored === 'light' || stored === 'dark' || stored === 'system') {
          setThemeState(stored);
        }
      }
    };

    void loadTheme();
  }, []);

  // 设置主题并持久化到数据库
  const setTheme = useCallback(async (newTheme: Theme) => {
    setThemeState(newTheme);
    localStorage.setItem('theme', newTheme);

    try {
      await setThemeApi(newTheme);
    } catch (error) {
      console.error('保存主题设置失败:', error);
    }
  }, []);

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

  // 监听系统主题变化并同步 html.dark class
  useEffect(() => {
    const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    setSystemDark(mediaQuery.matches);

    const handleChange = (e: MediaQueryListEvent) => {
      setSystemDark(e.matches);
    };

    mediaQuery.addEventListener('change', handleChange);
    return () => mediaQuery.removeEventListener('change', handleChange);
  }, []);

  const resolvedTheme: 'light' | 'dark' =
    theme === 'dark' || (theme === 'system' && systemDark) ? 'dark' : 'light';
  const isDarkActive = resolvedTheme === 'dark';

  useEffect(() => {
    document.documentElement.classList.toggle('dark', isDarkActive);
  }, [isDarkActive]);

  const navItems = [
    { path: '/dashboard', label: '首页', icon: SidebarDashboardIcon },
    {
      path: '/question-preview',
      label: '题库预览',
      icon: SidebarQuestionBankIcon,
      matchPaths: ['/question-preview', '/manual-entry', '/csv-import'],
    },
    { path: '/practice', label: '随机练题', icon: SidebarPracticeIcon },
    { path: '/wrong-book', label: '错题本', icon: SidebarWrongBookIcon },
    { path: '/ai-import', label: 'AI智能录入', icon: SidebarAiImportIcon },
    { path: '/ai-chat', label: 'AI问答', icon: SidebarAiChatIcon },
  ];

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCommandOpen((prev) => !prev);
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, []);

  const isSettingsHighlighted = settingsOpen || location.pathname === '/settings';

  return (
    <ThemeContext.Provider
      value={{
        theme,
        resolvedTheme,
        setTheme,
        appearance,
        updateAppearance,
        resetAppearance,
        openSettings,
      }}
    >
      <CommandPalette
        open={commandOpen}
        onClose={() => setCommandOpen(false)}
        onOpenSettings={() => openSettings('appearance')}
      />
      <SettingsDialog
        open={settingsOpen}
        activeTab={settingsTab}
        onTabChange={setSettingsTab}
        onClose={() => setSettingsOpen(false)}
      />
      <div className="app-canvas flex h-full overflow-hidden">
        <aside
          style={{ width: isSidebarOpen ? 228 : 68 }}
          className="relative z-20 flex shrink-0 flex-col overflow-visible bg-transparent transition-[width] duration-200"
        >
          <div
            className={cn(
              'flex items-center pt-1',
              isSidebarOpen ? 'gap-1 px-2.5' : 'justify-center gap-0.5 px-1',
            )}
          >
            <button
              type="button"
              onClick={() => setCommandOpen(true)}
              aria-label="快速导航 (Ctrl+K)"
              title="快速导航 (Ctrl+K)"
              className={cn(
                'inline-flex items-center justify-center rounded-lg text-gray-500 transition-colors hover:bg-black/[0.05] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.07] dark:hover:text-gray-100',
                isSidebarOpen ? 'size-8' : 'size-7',
              )}
            >
              <Search size={16} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              onClick={() => setIsSidebarOpen((prev) => !prev)}
              aria-label={isSidebarOpen ? '折叠侧边栏' : '展开侧边栏'}
              title={isSidebarOpen ? '折叠侧边栏' : '展开侧边栏'}
              className={cn(
                'inline-flex items-center justify-center rounded-lg text-gray-500 transition-colors hover:bg-black/[0.05] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.07] dark:hover:text-gray-100',
                isSidebarOpen ? 'size-8' : 'size-7',
              )}
            >
              {isSidebarOpen ? (
                <PanelLeftClose size={16} strokeWidth={1.75} />
              ) : (
                <PanelLeftOpen size={16} strokeWidth={1.75} />
              )}
            </button>
          </div>

          <nav className="flex-1 space-y-1 px-2.5 py-2.5">
            {navItems.map((item) => {
              const isMatchedSubroute = item.matchPaths?.includes(location.pathname) ?? false;
              return (
                <NavLink
                  key={item.path}
                  to={item.path}
                  className={({ isActive }) => {
                    const active = isActive || isMatchedSubroute;
                    return cn(
                      'group relative flex h-9 items-center gap-2.5 rounded-lg border px-3 text-[13px] transition-colors duration-150',
                      active
                        ? 'border-[#dedede] bg-[#eaeaea] font-medium text-gray-900 dark:border-[#323232] dark:bg-[#242424] dark:text-gray-100'
                        : 'border-transparent font-medium text-gray-600 hover:bg-black/[0.04] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.05] dark:hover:text-gray-100',
                      !isSidebarOpen && 'justify-center px-0',
                    );
                  }}
                >
                  {() => (
                    <>
                      <item.icon size={19} className="shrink-0" />
                      {isSidebarOpen && <span className="whitespace-nowrap">{item.label}</span>}
                      {!isSidebarOpen && (
                        <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-lg border border-gray-200 bg-gray-900 px-2.5 py-1 text-xs font-medium text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:border-gray-700 dark:bg-gray-100 dark:text-gray-900">
                          {item.label}
                        </span>
                      )}
                    </>
                  )}
                </NavLink>
              );
            })}
          </nav>

          <div className="border-t border-black/[0.06] p-2.5 pb-3 dark:border-white/[0.06]">
            <button
              type="button"
              onClick={() => openSettings('appearance')}
              aria-label="系统设置"
              aria-expanded={isSettingsHighlighted}
              className={cn(
                'group relative flex h-9 w-full items-center gap-2.5 rounded-lg border px-3 text-[13px] transition-colors duration-150',
                isSettingsHighlighted
                  ? 'border-[#dedede] bg-[#eaeaea] font-medium text-gray-900 dark:border-[#323232] dark:bg-[#242424] dark:text-gray-100'
                  : 'border-transparent font-medium text-gray-600 hover:bg-black/[0.04] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.05] dark:hover:text-gray-100',
                !isSidebarOpen && 'justify-center px-0',
              )}
            >
              <SidebarSettingsIcon size={19} className="shrink-0" />
              {isSidebarOpen && <span className="whitespace-nowrap">系统设置</span>}
              {!isSidebarOpen && (
                <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-lg border border-gray-200 bg-gray-900 px-2.5 py-1 text-xs font-medium text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:border-gray-700 dark:bg-gray-100 dark:text-gray-900">
                  系统设置
                </span>
              )}
            </button>
          </div>
        </aside>

        <div className="flex min-w-0 flex-1 flex-col overflow-hidden pb-3 pr-3">
          <main className="app-sheet flex min-h-0 flex-1 flex-col overflow-hidden">
            <div className="min-h-0 flex-1 overflow-auto px-6 py-6 [scrollbar-gutter:stable] lg:px-8 lg:py-7">
              <Outlet />
            </div>
          </main>
        </div>
      </div>
    </ThemeContext.Provider>
  );
};

export default Layout;
