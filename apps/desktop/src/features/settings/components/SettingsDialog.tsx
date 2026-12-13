import { useRef } from 'react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import { Server, X } from 'lucide-react';
import {
  DuotoneBookBookmark,
  DuotoneChatText,
  DuotoneDatabase,
  DuotoneKey,
  DuotonePalette,
} from '../../../components/MinimalIcons';
import { IconButton } from '../../../components/ui';
import { cn } from '../../../lib/utils';
import * as m from '../../../paraglide/messages';
import { useLocale } from '../../../shared/i18n/locale';
import ApiConfigSection from './ApiConfigSection';
import AppearanceSection from './AppearanceSection';
import McpSection from './McpSection';
import MigrationSection from './MigrationSection';
import PromptsSection from './PromptsSection';
import ThresholdSection from './ThresholdSection';

export type SettingsTabId = 'appearance' | 'api' | 'wrong-book' | 'prompts' | 'migration' | 'mcp';

type SettingsDialogProps = {
  open: boolean;
  activeTab: SettingsTabId;
  onTabChange: (tab: SettingsTabId) => void;
  onClose: () => void;
};

const SettingsDialog = ({ open, activeTab, onTabChange, onClose }: SettingsDialogProps) => {
  const { t } = useLocale();
  const contentRef = useRef<HTMLDivElement>(null);

  const navItems: Array<{
    id: SettingsTabId;
    label: string;
    title: string;
    icon: typeof DuotonePalette;
  }> = [
    {
      id: 'appearance',
      label: t(m.settings_tab_appearance),
      title: t(m.settings_tab_appearance),
      icon: DuotonePalette,
    },
    {
      id: 'api',
      label: t(m.settings_tab_api),
      title: t(m.settings_tab_api_title),
      icon: DuotoneKey,
    },
    {
      id: 'wrong-book',
      label: t(m.settings_tab_wrong_book),
      title: t(m.settings_tab_wrong_book_title),
      icon: DuotoneBookBookmark,
    },
    {
      id: 'prompts',
      label: t(m.settings_tab_prompts),
      title: t(m.settings_tab_prompts_title),
      icon: DuotoneChatText,
    },
    {
      id: 'migration',
      label: t(m.settings_tab_migration),
      title: t(m.settings_tab_migration_title),
      icon: DuotoneDatabase,
    },
    {
      id: 'mcp',
      label: t(m.settings_tab_mcp),
      title: t(m.settings_tab_mcp_title),
      icon: Server as unknown as typeof DuotonePalette,
    },
  ];

  const currentItem = navItems.find((item) => item.id === activeTab) ?? navItems[0];

  return (
    <DialogPrimitive.Root open={open} onOpenChange={(nextOpen) => !nextOpen && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-40 bg-black/35 backdrop-blur-[2px] data-[state=open]:animate-fade-in data-[state=closed]:animate-fade-out" />
        <DialogPrimitive.Content
          ref={contentRef}
          tabIndex={-1}
          aria-describedby={undefined}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            contentRef.current?.focus({ preventScroll: true });
          }}
          className={cn(
            'fixed left-1/2 top-1/2 z-40 flex h-[min(86vh,680px)] w-[min(92vw,860px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-2xl border border-gray-200 bg-white shadow-popover outline-none dark:border-[#292929] dark:bg-[#161616] sm:flex-row',
            'data-[state=open]:animate-dialog-in data-[state=closed]:animate-dialog-out',
          )}
        >
          {/* 弹窗内部左侧设置导航栏 */}
          <aside className="flex shrink-0 flex-col border-b border-gray-200/80 bg-[#fafafa] p-3 dark:border-[#292929] dark:bg-[#121212] sm:w-[200px] sm:border-b-0 sm:border-r">
            <div className="mb-2 flex items-center justify-between px-2.5 pt-1">
              <span className="text-xs font-semibold tracking-wide text-gray-500 dark:text-gray-400">
                {t(m.settings_title)}
              </span>
              <div className="sm:hidden">
                <IconButton
                  label={t(m.settings_close)}
                  icon={X}
                  variant="ghost"
                  onClick={onClose}
                />
              </div>
            </div>
            <nav
              aria-label={t(m.settings_title)}
              className="flex flex-row gap-1 overflow-x-auto sm:flex-col sm:overflow-visible"
            >
              {navItems.map((item) => {
                const Icon = item.icon;
                const active = item.id === activeTab;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => onTabChange(item.id)}
                    aria-current={active ? 'page' : undefined}
                    className={cn(
                      'flex h-9 shrink-0 items-center gap-2.5 rounded-lg border px-2.5 text-[13px] transition-colors duration-150',
                      active
                        ? 'border-[#dedede] bg-[#eaeaea] font-medium text-gray-900 dark:border-[#323232] dark:bg-[#242424] dark:text-gray-100'
                        : 'border-transparent font-medium text-gray-600 hover:bg-black/[0.04] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.05] dark:hover:text-gray-100',
                    )}
                  >
                    <Icon size={17} className="shrink-0" />
                    <span className="whitespace-nowrap">{item.label}</span>
                  </button>
                );
              })}
            </nav>
          </aside>

          {/* 弹窗内部右侧内容展示区 */}
          <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-white dark:bg-[#161616]">
            <header className="flex shrink-0 items-center justify-between px-6 pb-2 pt-5">
              <DialogPrimitive.Title className="text-base font-semibold text-gray-900 dark:text-gray-100">
                {currentItem.title}
              </DialogPrimitive.Title>
              <div className="hidden sm:block">
                <IconButton
                  label={t(m.settings_close)}
                  icon={X}
                  variant="ghost"
                  onClick={onClose}
                />
              </div>
            </header>

            <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-6 pt-1">
              {activeTab === 'appearance' && <AppearanceSection embedded />}
              {activeTab === 'api' && <ApiConfigSection embedded />}
              {activeTab === 'wrong-book' && <ThresholdSection embedded />}
              {activeTab === 'prompts' && <PromptsSection embedded />}
              {activeTab === 'migration' && <MigrationSection embedded />}
              {activeTab === 'mcp' && <McpSection embedded />}
            </div>
          </div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
};

export default SettingsDialog;
