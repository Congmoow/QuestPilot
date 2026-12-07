import { useContext } from 'react';
import { Monitor, Moon, Palette, Sun } from 'lucide-react';
import { ThemeContext } from '../../../components/Layout';
import { SurfaceCard } from '../../../components/ui';
import { cn } from '../../../lib/utils';

const THEME_OPTIONS = [
  {
    value: 'system' as const,
    label: '跟随系统',
    description: '自动同步操作系统外观',
    icon: Monitor,
  },
  {
    value: 'light' as const,
    label: '浅色模式',
    description: '高对比度日间阅读界面',
    icon: Sun,
  },
  {
    value: 'dark' as const,
    label: '深色模式',
    description: '低眩光夜间护眼界面',
    icon: Moon,
  },
];

const AppearanceSection = () => {
  const { theme, resolvedTheme, setTheme } = useContext(ThemeContext);

  return (
    <SurfaceCard padding="p-6">
      <div className="mb-4 flex items-start gap-4">
        <div className="ui-icon-tile size-12 bg-sky-50 text-sky-600 dark:bg-sky-950/50 dark:text-sky-300">
          <Palette size={24} />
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
                'flex items-center gap-3 rounded-2xl border p-3.5 text-left transition-colors',
                active
                  ? 'border-primary bg-primary-soft/60 text-primary dark:border-blue-500 dark:bg-blue-950/40 dark:text-blue-300'
                  : 'border-gray-200 bg-white text-gray-700 hover:border-blue-200 hover:bg-blue-50/40 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-200 dark:hover:border-gray-600 dark:hover:bg-gray-700/60',
              )}
            >
              <div
                className={cn(
                  'flex size-10 shrink-0 items-center justify-center rounded-xl',
                  active
                    ? 'bg-primary text-white'
                    : 'bg-gray-100 text-gray-500 dark:bg-gray-700 dark:text-gray-300',
                )}
              >
                <Icon size={18} />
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
