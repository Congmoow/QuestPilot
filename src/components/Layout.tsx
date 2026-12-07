import React, { useState, useEffect, useCallback, useRef, type FC } from 'react';
import { Outlet, NavLink, useLocation } from 'react-router-dom';
import { ChevronLeft, ChevronRight, Moon, Search, Sun } from 'lucide-react';
import { DuotoneMoon, DuotoneSun } from './MinimalIcons';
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
          style={{ width: isSidebarOpen ? 228 : 64 }}
          className="relative z-20 flex shrink-0 flex-col overflow-visible bg-transparent transition-[width] duration-200"
        >
          <div className={cn('px-3 pt-1.5', !isSidebarOpen && 'flex justify-center px-2')}>
            {isSidebarOpen ? (
              <button
                type="button"
                onClick={() => setCommandOpen(true)}
                className="flex h-9 w-full items-center justify-between gap-2 rounded-control border border-black/[0.08] bg-white/90 px-3 text-xs font-medium text-gray-500 shadow-[0_1px_2px_rgba(0,0,0,0.03)] transition-colors hover:border-black/[0.14] hover:bg-white hover:text-gray-900 dark:border-white/[0.08] dark:bg-[#161616] dark:text-gray-400 dark:hover:border-white/[0.14] dark:hover:bg-[#1f1f1f] dark:hover:text-gray-100"
                title="快速跳转页面 (Ctrl+K)"
              >
                <span className="flex items-center gap-2 truncate">
                  <Search size={14} strokeWidth={1.7} className="shrink-0" />
                  快速导航...
                </span>
                <kbd className="rounded border border-gray-200/90 bg-gray-50 px-1.5 py-0.5 font-mono text-[10px] font-medium text-gray-400 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-500">
                  Ctrl K
                </kbd>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => setCommandOpen(true)}
                aria-label="快速导航 (Ctrl+K)"
                title="快速导航 (Ctrl+K)"
                className="flex size-9 items-center justify-center rounded-control border border-black/[0.08] bg-white/90 text-gray-500 shadow-[0_1px_2px_rgba(0,0,0,0.03)] transition-colors hover:border-black/[0.14] hover:bg-white hover:text-gray-900 dark:border-white/[0.08] dark:bg-[#161616] dark:text-gray-400 dark:hover:bg-[#1f1f1f] dark:hover:text-gray-100"
              >
                <Search size={15} strokeWidth={1.7} />
              </button>
            )}
          </div>

          <nav className="flex-1 space-y-1 px-2.5 py-3">
            {navItems.map((item) => {
              const isMatchedSubroute = item.matchPaths?.includes(location.pathname) ?? false;
              return (
                <NavLink
                  key={item.path}
                  to={item.path}
                  className={({ isActive }) => {
                    const active = isActive || isMatchedSubroute;
                    return cn(
                      'group relative flex h-10 items-center gap-2.5 rounded-control px-3 text-[13px] transition-colors duration-150',
                      active
                        ? 'bg-white font-semibold text-gray-900 shadow-[0_1px_2px_rgba(0,0,0,0.05)] ring-1 ring-black/[0.06] dark:bg-[#1f1f1f] dark:text-gray-100 dark:ring-white/[0.08]'
                        : 'font-medium text-gray-600 hover:bg-black/[0.045] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.05] dark:hover:text-gray-100',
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

          <div className="space-y-1.5 border-t border-black/[0.06] p-2.5 pb-3 dark:border-white/[0.06]">
            <button
              type="button"
              onClick={handleToggleTheme}
              aria-label={isDarkActive ? '切换到浅色模式' : '切换到深色模式'}
              title={isDarkActive ? '切换到浅色模式' : '切换到深色模式'}
              className={cn(
                'group relative flex h-10 w-full items-center justify-between rounded-control px-3 text-sm font-medium text-gray-600 transition-colors hover:bg-black/[0.045] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.06] dark:hover:text-gray-100',
                !isSidebarOpen && 'justify-center px-0',
              )}
            >
              <span className="flex items-center gap-2.5">
                {isDarkActive ? (
                  <DuotoneMoon size={18} className="shrink-0" />
                ) : (
                  <DuotoneSun size={18} className="shrink-0" />
                )}
                {isSidebarOpen && (
                  <span className="whitespace-nowrap text-xs font-medium">
                    {isDarkActive ? '深色模式' : '浅色模式'}
                  </span>
                )}
              </span>

              {isSidebarOpen && (
                <span
                  className={cn(
                    'relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors',
                    isDarkActive ? 'bg-gray-200' : 'bg-black/[0.12]',
                  )}
                >
                  <span
                    className={cn(
                      'inline-flex size-4 items-center justify-center rounded-full shadow-sm transition-transform',
                      isDarkActive
                        ? 'translate-x-4 bg-gray-900 text-white'
                        : 'translate-x-0.5 bg-white text-gray-700',
                    )}
                  >
                    {isDarkActive ? <Moon size={10} /> : <Sun size={10} />}
                  </span>
                </span>
              )}

              {!isSidebarOpen && (
                <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-lg bg-gray-900 px-2.5 py-1 text-xs font-medium text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:bg-gray-100 dark:text-gray-900">
                  {isDarkActive ? '切换为浅色模式' : '切换为深色模式'}
                </span>
              )}
            </button>

            <button
              type="button"
              onClick={() => setIsSidebarOpen((prev) => !prev)}
              className="flex h-8 w-full items-center justify-center rounded-control text-gray-400 transition-colors hover:bg-black/[0.045] hover:text-gray-900 dark:text-gray-500 dark:hover:bg-white/[0.06] dark:hover:text-gray-100"
              aria-label={isSidebarOpen ? '折叠侧边栏' : '展开侧边栏'}
              title={isSidebarOpen ? '折叠侧边栏' : '展开侧边栏'}
            >
              {isSidebarOpen ? (
                <ChevronLeft size={17} strokeWidth={1.7} />
              ) : (
                <ChevronRight size={17} strokeWidth={1.7} />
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
