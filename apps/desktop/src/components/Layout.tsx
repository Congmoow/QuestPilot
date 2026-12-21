import { Suspense, lazy, useState, useEffect, useCallback, useMemo, useRef, type FC } from 'react';
import { Link, Outlet, useRouterState } from '@tanstack/react-router';
import { ArrowUp, Loader2, PanelLeftClose, PanelLeftOpen, Search } from 'lucide-react';
import { AppUiContext } from '../shared/ui/AppUiContext';
import { APP_NAV_ITEMS, SIDEBAR_NAV_ITEMS } from '../app/navigation';
import { cn } from '../lib/utils';
import { SidebarSettingsIcon } from './SidebarIcons';
import type { SettingsTabId } from '../types/navigation';
import { useAppUpdater } from '../entities/updater/useAppUpdater';
import * as m from '../paraglide/messages';
import { useLocale } from '../shared/i18n/locale';
import { ScrollContainerContext } from '../shared/theme/ThemeContext';

const LazyCommandPalette = lazy(() =>
  import('./ui/command-palette').then((mod) => ({ default: mod.CommandPalette })),
);
const LazySettingsDialog = lazy(() => import('../features/settings/components/SettingsDialog'));
const LazyUpdateDialog = lazy(() => import('../features/updater/components/UpdateDialog'));

const SIDEBAR_COLLAPSE_WIDTH = 1040;

const Layout: FC = () => {
  const { t } = useLocale();
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const mainScrollRef = useRef<HTMLDivElement | null>(null);
  const [isSidebarOpen, setIsSidebarOpen] = useState(() =>
    typeof window !== 'undefined' ? window.innerWidth >= SIDEBAR_COLLAPSE_WIDTH : true,
  );
  const wasCompactRef = useRef(
    typeof window !== 'undefined' ? window.innerWidth < SIDEBAR_COLLAPSE_WIDTH : false,
  );
  const [commandOpen, setCommandOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTabId>('appearance');
  const [updateDialogOpen, setUpdateDialogOpen] = useState(false);

  const {
    updateInfo,
    hasUpdate,
    installing: updateInstalling,
    progress: updateProgress,
    installError: updateInstallError,
    startUpdate,
    openReleasePage,
    clearInstallState,
  } = useAppUpdater();

  const openSettings = useCallback((tab: SettingsTabId = 'appearance') => {
    setSettingsTab(tab);
    setSettingsOpen(true);
  }, []);

  const openUpdateDialog = useCallback(() => {
    setSettingsOpen(false);
    setUpdateDialogOpen(true);
  }, []);

  const appUiValue = useMemo(
    () => ({ openSettings, openUpdateDialog }),
    [openSettings, openUpdateDialog],
  );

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

  const commandItems = useMemo(
    () =>
      APP_NAV_ITEMS.map((item) => ({
        path: item.path,
        label: t(item.label),
        description: item.description,
        keywords: item.keywords,
        icon: item.paletteIcon,
      })),
    [t],
  );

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

  const isSettingsHighlighted = settingsOpen || pathname === '/settings';

  return (
    <AppUiContext.Provider value={appUiValue}>
      {commandOpen && (
        <Suspense fallback={null}>
          <LazyCommandPalette
            open={commandOpen}
            items={commandItems}
            onClose={() => setCommandOpen(false)}
            onOpenSettings={() => openSettings('appearance')}
          />
        </Suspense>
      )}
      {settingsOpen && (
        <Suspense fallback={null}>
          <LazySettingsDialog
            open={settingsOpen}
            activeTab={settingsTab}
            onTabChange={setSettingsTab}
            onClose={() => setSettingsOpen(false)}
          />
        </Suspense>
      )}
      {updateDialogOpen && (
        <Suspense fallback={null}>
          <LazyUpdateDialog
            open={updateDialogOpen}
            onClose={() => {
              setUpdateDialogOpen(false);
              clearInstallState();
            }}
            updateInfo={updateInfo}
            installing={updateInstalling}
            progress={updateProgress}
            installError={updateInstallError}
            onStartUpdate={startUpdate}
            onOpenReleasePage={openReleasePage}
          />
        </Suspense>
      )}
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
              aria-label={t(m.sidebar_quick_nav)}
              title={t(m.sidebar_quick_nav)}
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
              aria-label={isSidebarOpen ? t(m.sidebar_collapse) : t(m.sidebar_expand)}
              title={isSidebarOpen ? t(m.sidebar_collapse) : t(m.sidebar_expand)}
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
            {hasUpdate && isSidebarOpen && updateInfo && (
              <button
                type="button"
                data-testid="sidebar-update-button"
                onClick={openUpdateDialog}
                aria-label={`有可用更新 v${updateInfo.latestVersion}，点击更新`}
                title={`发现新版本 v${updateInfo.latestVersion}，点击直接更新`}
                className="ml-auto inline-flex h-7 items-center gap-1 rounded-full border border-emerald-500/40 bg-emerald-500/12 px-2.5 text-xs font-semibold text-emerald-700 transition-colors hover:border-emerald-500/60 hover:bg-emerald-500/20 active:scale-[0.98] dark:border-emerald-400/40 dark:bg-emerald-400/15 dark:text-emerald-300 dark:hover:bg-emerald-400/25"
              >
                {updateInstalling ? (
                  <Loader2 size={13} className="shrink-0 animate-spin" />
                ) : (
                  <ArrowUp size={13} strokeWidth={2.5} className="shrink-0" />
                )}
                <span>
                  {updateInstalling && updateProgress?.percent != null
                    ? `${updateProgress.percent}%`
                    : '更新'}
                </span>
              </button>
            )}
          </div>

          {hasUpdate && !isSidebarOpen && updateInfo && (
            <div className="flex justify-center px-1 pt-1.5">
              <button
                type="button"
                data-testid="sidebar-update-button"
                onClick={openUpdateDialog}
                aria-label={`有可用更新 v${updateInfo.latestVersion}，点击更新`}
                title={`发现新版本 v${updateInfo.latestVersion}，点击直接更新`}
                className="group relative inline-flex size-8 items-center justify-center rounded-full border border-emerald-500/40 bg-emerald-500/15 text-emerald-600 transition-colors hover:border-emerald-500/60 hover:bg-emerald-500/25 dark:border-emerald-400/40 dark:bg-emerald-400/15 dark:text-emerald-300 dark:hover:bg-emerald-400/25"
              >
                {updateInstalling ? (
                  <Loader2 size={15} className="animate-spin" />
                ) : (
                  <ArrowUp size={15} strokeWidth={2.5} />
                )}
                <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-lg border border-gray-200 bg-gray-900 px-2.5 py-1 text-xs font-medium text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:border-gray-700 dark:bg-gray-100 dark:text-gray-900">
                  更新至 v{updateInfo.latestVersion}
                </span>
              </button>
            </div>
          )}

          <nav className="flex-1 space-y-1 px-2.5 py-2.5">
            {SIDEBAR_NAV_ITEMS.map((item) => {
              const label = t(item.label);
              const Icon = item.sidebar.icon;
              const active =
                pathname === item.path || (item.sidebar.matchPaths?.includes(pathname) ?? false);
              return (
                <Link
                  key={item.path}
                  to={item.path}
                  className={cn(
                    'group relative flex h-9 items-center gap-2.5 rounded-lg border px-3 text-[13px] transition-colors duration-150',
                    active
                      ? 'border-[#dedede] bg-[#eaeaea] font-medium text-gray-900 dark:border-[#323232] dark:bg-[#242424] dark:text-gray-100'
                      : 'border-transparent font-medium text-gray-600 hover:bg-black/[0.04] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.05] dark:hover:text-gray-100',
                    !isSidebarOpen && 'justify-center px-0',
                  )}
                >
                  <Icon size={19} className="shrink-0" />
                  {isSidebarOpen && <span className="whitespace-nowrap">{label}</span>}
                  {!isSidebarOpen && (
                    <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-lg border border-gray-200 bg-gray-900 px-2.5 py-1 text-xs font-medium text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:border-gray-700 dark:bg-gray-100 dark:text-gray-900">
                      {label}
                    </span>
                  )}
                </Link>
              );
            })}
          </nav>

          <div className="border-t border-black/[0.06] p-2.5 pb-3 dark:border-white/[0.06]">
            <button
              type="button"
              onClick={() => openSettings('appearance')}
              aria-label={t(m.nav_settings)}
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
              {isSidebarOpen && <span className="whitespace-nowrap">{t(m.nav_settings)}</span>}
              {!isSidebarOpen && (
                <span className="pointer-events-none absolute left-full z-50 ml-3 whitespace-nowrap rounded-lg border border-gray-200 bg-gray-900 px-2.5 py-1 text-xs font-medium text-white opacity-0 shadow-popover transition-opacity group-hover:opacity-100 dark:border-gray-700 dark:bg-gray-100 dark:text-gray-900">
                  {t(m.nav_settings)}
                </span>
              )}
            </button>
          </div>
        </aside>

        <div className="flex min-w-0 flex-1 flex-col overflow-hidden pb-3 pr-3">
          <main className="app-sheet flex min-h-0 flex-1 flex-col overflow-hidden">
            <ScrollContainerContext.Provider value={mainScrollRef}>
              <div
                ref={mainScrollRef}
                data-scroll-container="main"
                className="min-h-0 flex-1 overflow-auto px-6 py-6 [scrollbar-gutter:stable] lg:px-8 lg:py-7"
              >
                <Outlet />
              </div>
            </ScrollContainerContext.Provider>
          </main>
        </div>
      </div>
    </AppUiContext.Provider>
  );
};

export default Layout;
