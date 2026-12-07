import React, { useState, useEffect, useCallback, useRef, type FC } from 'react';
import { Outlet, NavLink, useLocation } from 'react-router-dom';
import { ChevronLeft, ChevronRight, Moon, Search, Sun } from 'lucide-react';
import { cn } from '../lib/utils';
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

type Theme = 'light' | 'dark' | 'system';

type ThemeContextValue = {
  theme: Theme;
  resolvedTheme: 'light' | 'dark';
  setTheme: (t: Theme) => void;
};

export const ThemeContext = React.createContext<ThemeContextValue>({
  theme: 'system',
  resolvedTheme: 'light',
  setTheme: () => {},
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
  const [systemDark, setSystemDark] = useState(() =>
    typeof window !== 'undefined'
      ? window.matchMedia('(prefers-color-scheme: dark)').matches
      : false,
  );
  const [commandOpen, setCommandOpen] = useState(false);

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
    { path: '/settings', label: '系统设置', icon: SidebarSettingsIcon },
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

  const handleToggleTheme = () => {
    void setTheme(isDarkActive ? 'light' : 'dark');
  };

  return (
    <ThemeContext.Provider value={{ theme, resolvedTheme, setTheme }}>
      <CommandPalette open={commandOpen} onClose={() => setCommandOpen(false)} />
      <div className="app-canvas flex h-full overflow-hidden">
        <aside
          style={{ width: isSidebarOpen ? 248 : 76 }}
          className="relative z-20 flex shrink-0 flex-col overflow-visible border-r border-gray-200/80 bg-white shadow-[8px_0_28px_rgba(15,23,42,0.04)] transition-[width] duration-200 dark:border-gray-800 dark:bg-gray-900"
        >
          <div className={cn('px-3 pt-4', !isSidebarOpen && 'flex justify-center px-2')}>
            {isSidebarOpen ? (
              <button
                type="button"
                onClick={() => setCommandOpen(true)}
                className="flex h-10 w-full items-center justify-between gap-2 rounded-xl border border-gray-200/80 bg-gray-50/80 px-3 text-xs font-medium text-gray-500 transition-colors hover:border-primary-secondary/60 hover:bg-primary-soft/60 hover:text-primary dark:border-gray-700/80 dark:bg-gray-800/80 dark:text-gray-400 dark:hover:border-primary-secondary/50 dark:hover:text-blue-300"
                title="快速跳转页面 (Ctrl+K)"
              >
                <span className="flex items-center gap-2 truncate">
                  <Search size={14} className="shrink-0" />
                  快速导航...
                </span>
                <kbd className="rounded border border-gray-200 bg-white px-1.5 py-0.5 text-[10px] font-semibold text-gray-400 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-500">
                  Ctrl K
                </kbd>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => setCommandOpen(true)}
                aria-label="快速导航 (Ctrl+K)"
                title="快速导航 (Ctrl+K)"
                className="flex size-10 items-center justify-center rounded-xl border border-gray-200/80 bg-gray-50/80 text-gray-500 transition-colors hover:border-primary-secondary/60 hover:bg-primary-soft/60 hover:text-primary dark:border-gray-700/80 dark:bg-gray-800/80 dark:text-gray-400 dark:hover:text-blue-300"
              >
                <Search size={16} />
              </button>
            )}
          </div>

          <nav className="flex-1 space-y-1.5 px-3 py-4">
            {navItems.map((item) => {
              const isMatchedSubroute = item.matchPaths?.includes(location.pathname) ?? false;
              return (
                <NavLink
                  key={item.path}
                  to={item.path}
                  className={({ isActive }) => {
                    const active = isActive || isMatchedSubroute;
                    return cn(
                      'group relative flex h-11 items-center gap-3 rounded-2xl px-4 text-sm font-semibold transition-all duration-200',
                      active
                        ? 'bg-primary-soft text-primary shadow-sm dark:text-blue-300'
                        : 'text-gray-700 hover:bg-gray-50 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-800 dark:hover:text-white',
                      !isSidebarOpen && 'justify-center px-0',
                    );
                  }}
                >
                  {() => (
                    <>
                      <item.icon size={20} className="min-w-[20px]" />
                      {isSidebarOpen && <span className="whitespace-nowrap">{item.label}</span>}
                      {!isSidebarOpen && (
                        <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-xl bg-gray-900 px-3 py-1.5 text-xs font-semibold text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:bg-gray-700">
                          {item.label}
                        </span>
                      )}
                    </>
                  )}
                </NavLink>
              );
            })}
          </nav>

          <div className="space-y-2 border-t border-gray-100 p-3 dark:border-gray-800">
            <button
              type="button"
              onClick={handleToggleTheme}
              aria-label={isDarkActive ? '切换到浅色模式' : '切换到深色模式'}
              title={isDarkActive ? '切换到浅色模式' : '切换到深色模式'}
              className={cn(
                'group relative flex h-11 w-full items-center justify-between rounded-2xl px-3 text-sm font-medium text-gray-700 transition-colors hover:bg-primary-soft/60 hover:text-primary dark:text-gray-300 dark:hover:bg-gray-800 dark:hover:text-blue-300',
                !isSidebarOpen && 'justify-center px-0',
              )}
            >
              <span className="flex items-center gap-2.5">
                {isDarkActive ? (
                  <Moon size={18} className="shrink-0 text-blue-300" />
                ) : (
                  <Sun size={18} className="shrink-0 text-amber-500" />
                )}
                {isSidebarOpen && (
                  <span className="whitespace-nowrap text-xs font-semibold">
                    {isDarkActive ? '深色模式' : '浅色模式'}
                  </span>
                )}
              </span>

              {isSidebarOpen && (
                <span
                  className={cn(
                    'relative inline-flex h-6 w-11 shrink-0 items-center rounded-full transition-colors',
                    isDarkActive ? 'bg-primary' : 'bg-gray-200 dark:bg-gray-700',
                  )}
                >
                  <span
                    className={cn(
                      'inline-flex size-5 items-center justify-center rounded-full bg-white text-gray-600 shadow-sm transition-transform',
                      isDarkActive ? 'translate-x-5 text-primary' : 'translate-x-0.5',
                    )}
                  >
                    {isDarkActive ? <Moon size={12} /> : <Sun size={12} />}
                  </span>
                </span>
              )}

              {!isSidebarOpen && (
                <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-xl bg-gray-900 px-3 py-1.5 text-xs font-semibold text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:bg-gray-700">
                  {isDarkActive ? '切换为浅色模式' : '切换为深色模式'}
                </span>
              )}
            </button>

            <button
              type="button"
              onClick={() => setIsSidebarOpen((prev) => !prev)}
              className="flex h-9 w-full items-center justify-center rounded-xl text-gray-500 transition-colors hover:bg-gray-100 hover:text-gray-900 dark:text-gray-400 dark:hover:bg-gray-800 dark:hover:text-white"
              aria-label={isSidebarOpen ? '折叠侧边栏' : '展开侧边栏'}
              title={isSidebarOpen ? '折叠侧边栏' : '展开侧边栏'}
            >
              {isSidebarOpen ? <ChevronLeft size={19} /> : <ChevronRight size={19} />}
            </button>
          </div>
        </aside>

        <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <main className="flex min-h-0 flex-1 flex-col overflow-hidden">
            <div className="min-h-0 flex-1 overflow-auto px-6 py-7 [scrollbar-gutter:stable] lg:px-9 lg:py-8">
              <Outlet />
            </div>
          </main>
        </div>
      </div>
    </ThemeContext.Provider>
  );
};

export default Layout;
