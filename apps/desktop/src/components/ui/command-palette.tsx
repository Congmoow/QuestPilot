import { useEffect, useCallback, type ComponentType } from 'react';
import { Command } from 'cmdk';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import { useNavigate } from '@tanstack/react-router';
import { Search } from 'lucide-react';
import { cn } from '../../lib/utils';
import { useLocale } from '../../shared/i18n/locale';
import * as m from '../../paraglide/messages.js';

export type CommandPaletteNavItem = {
  path: string;
  label: string;
  description: string;
  keywords: string;
  icon: ComponentType<{ size?: number; className?: string }>;
};

type CommandPaletteProps = {
  open: boolean;
  items: readonly CommandPaletteNavItem[];
  onClose: () => void;
  onOpenSettings?: () => void;
};

export function CommandPalette({ open, items, onClose, onOpenSettings }: CommandPaletteProps) {
  const { t } = useLocale();
  const navigate = useNavigate();

  const handleSelect = useCallback(
    (path: string) => {
      onClose();
      if (path === '/settings' && onOpenSettings) {
        onOpenSettings();
        return;
      }
      void navigate({ to: path });
    },
    [navigate, onClose, onOpenSettings],
  );

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && open) {
        onClose();
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, [open, onClose]);

  return (
    <DialogPrimitive.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay
          className={cn(
            'fixed inset-0 z-50 bg-black/40 backdrop-blur-[2px]',
            'data-[state=open]:animate-fade-in data-[state=closed]:animate-fade-out',
          )}
        />
        <DialogPrimitive.Content
          className={cn(
            'fixed left-1/2 top-[20%] z-50 w-full max-w-xl -translate-x-1/2',
            'overflow-hidden rounded-card border border-gray-200 bg-white shadow-popover',
            'dark:border-gray-800 dark:bg-[#161616]',
            'data-[state=open]:animate-command-in data-[state=closed]:animate-fade-out',
          )}
          aria-label="命令面板"
        >
          <DialogPrimitive.Title className="sr-only">命令面板</DialogPrimitive.Title>
          <DialogPrimitive.Description className="sr-only">
            搜索并快速导航到任意页面
          </DialogPrimitive.Description>

          <Command className="flex flex-col" shouldFilter>
            <div className="flex items-center gap-3 border-b border-gray-100 px-4 dark:border-gray-700">
              <Search size={17} strokeWidth={1.75} className="shrink-0 text-gray-400" />
              <Command.Input
                placeholder={t(m.cmd_placeholder)}
                className={cn(
                  'h-14 flex-1 bg-transparent text-sm font-medium text-gray-900 placeholder:text-gray-400',
                  'outline-none dark:text-white',
                )}
              />
              <kbd className="hidden rounded-lg border border-gray-200 bg-gray-100 px-2 py-1 text-xs font-semibold text-gray-500 dark:border-gray-700 dark:bg-gray-700 dark:text-gray-400 sm:block">
                ESC
              </kbd>
            </div>

            <Command.List className="max-h-80 overflow-y-auto p-2">
              <Command.Empty className="py-8 text-center text-sm text-gray-500 dark:text-gray-400">
                {t(m.cmd_empty)}
              </Command.Empty>

              <Command.Group
                heading={t(m.cmd_group_nav)}
                className="[&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:py-2 [&_[cmdk-group-heading]]:text-xs [&_[cmdk-group-heading]]:font-semibold [&_[cmdk-group-heading]]:text-gray-400"
              >
                {items.map((item) => {
                  const Icon = item.icon;
                  return (
                    <Command.Item
                      key={item.path}
                      value={`${item.label} ${item.description} ${item.keywords}`}
                      onSelect={() => handleSelect(item.path)}
                      className={cn(
                        'flex cursor-pointer items-center gap-3 rounded-xl px-3 py-2.5',
                        'text-sm transition-colors',
                        'aria-selected:bg-gray-100 aria-selected:text-gray-900',
                        'hover:bg-gray-50 dark:hover:bg-gray-800/70',
                        'dark:aria-selected:bg-gray-800 dark:aria-selected:text-gray-100',
                      )}
                    >
                      <Icon size={18} className="shrink-0 text-gray-600 dark:text-gray-400" />
                      <div className="min-w-0 flex-1">
                        <p className="font-semibold text-gray-900 dark:text-white">{item.label}</p>
                        <p className="text-xs text-gray-500 dark:text-gray-400">
                          {item.description}
                        </p>
                      </div>
                    </Command.Item>
                  );
                })}
              </Command.Group>
            </Command.List>

            <div className="flex items-center gap-4 border-t border-gray-100 px-4 py-2.5 dark:border-gray-700">
              <span className="flex items-center gap-1.5 text-xs text-gray-400">
                <kbd className="rounded border border-gray-200 bg-gray-100 px-1.5 py-0.5 text-[11px] dark:border-gray-700 dark:bg-gray-700">
                  ↑↓
                </kbd>
                导航
              </span>
              <span className="flex items-center gap-1.5 text-xs text-gray-400">
                <kbd className="rounded border border-gray-200 bg-gray-100 px-1.5 py-0.5 text-[11px] dark:border-gray-700 dark:bg-gray-700">
                  ↵
                </kbd>
                打开
              </span>
              <span className="flex items-center gap-1.5 text-xs text-gray-400">
                <kbd className="rounded border border-gray-200 bg-gray-100 px-1.5 py-0.5 text-[11px] dark:border-gray-700 dark:bg-gray-700">
                  ESC
                </kbd>
                关闭
              </span>
            </div>
          </Command>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
