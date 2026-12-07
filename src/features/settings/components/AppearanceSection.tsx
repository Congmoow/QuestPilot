import { useContext } from 'react';
import {
  DuotoneMonitor,
  DuotoneMoon,
  DuotonePalette,
  DuotoneSun,
} from '../../../components/MinimalIcons';
import { ThemeContext } from '../../../components/Layout';
import { SurfaceCard } from '../../../components/ui';
import { cn } from '../../../lib/utils';

const THEME_OPTIONS = [
  {
    value: 'system' as const,
    label: '跟随系统',
    description: '自动同步操作系统外观',
    icon: DuotoneMonitor,
  },
  {
    value: 'light' as const,
    label: '浅色模式',
    description: '高对比度日间阅读界面',
    icon: DuotoneSun,
  },
  {
    value: 'dark' as const,
    label: '深色模式',
    description: '低眩光夜间护眼界面',
    icon: DuotoneMoon,
  },
];

const AppearanceSection = () => {
  const { theme, resolvedTheme, setTheme } = useContext(ThemeContext);

  return (
    <SurfaceCard padding="p-6">
      <div className="mb-4 flex items-start gap-4">
        <div className="ui-icon-tile size-11">
          <DuotonePalette size={22} />
        </div>
        <div>
          <h2 className="text-base font-bold text-gray-900 dark:text-white">外观与主题</h2>
          <p className="mt-1 text-xs leading-5 text-gray-500 dark:text-gray-400">
            选择界面配色模式；当前生效：{resolvedTheme === 'dark' ? '深色外观' : '浅色外观'}。
          </p>
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-3">
        {THEME_OPTIONS.map((option) => {
          const Icon = option.icon;
          const active = theme === option.value;
          return (
            <button
              key={option.value}
              type="button"
              onClick={() => setTheme(option.value)}
              aria-pressed={active}
              className={cn(
                'flex items-center gap-3 rounded-card border p-3.5 text-left transition-colors',
                active
                  ? 'border-gray-900 bg-white text-gray-900 dark:border-gray-200 dark:bg-[#141417] dark:text-gray-100'
                  : 'border-gray-200/90 bg-white text-gray-700 hover:border-gray-300 hover:bg-gray-50/70 dark:border-[#27272d] dark:bg-[#141417] dark:text-gray-300 dark:hover:border-gray-600 dark:hover:bg-[#1d1d22]',
              )}
            >
              <div
                className={cn(
                  'flex size-9 shrink-0 items-center justify-center rounded-lg border',
                  active
                    ? 'border-gray-900 bg-gray-900 text-white dark:border-gray-100 dark:bg-gray-100 dark:text-gray-900'
                    : 'border-gray-200 bg-gray-50 text-gray-500 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300',
                )}
              >
                <Icon size={20} />
              </div>
              <div className="min-w-0">
                <div className="text-sm font-bold">{option.label}</div>
                <div className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
                  {option.description}
                </div>
              </div>
            </button>
          );
        })}
      </div>
    </SurfaceCard>
  );
};

export default AppearanceSection;
