import { useContext } from 'react';
import { RotateCcw } from 'lucide-react';
import {
  DuotoneMonitor,
  DuotoneMoon,
  DuotonePalette,
  DuotoneSun,
} from '../../../components/MinimalIcons';
import { ThemeContext } from '../../../components/Layout';
import { SurfaceCard } from '../../../components/ui';
import {
  DEFAULT_APPEARANCE_PREFERENCES,
  FONT_FAMILY_META,
  FONT_SIZE_META,
  type FontFamilyPreset,
  type FontSizePreset,
} from '../../../lib/appearance';
import { cn } from '../../../lib/utils';

const THEME_OPTIONS = [
  { value: 'system' as const, label: '跟随系统', icon: DuotoneMonitor },
  { value: 'light' as const, label: '浅色', icon: DuotoneSun },
  { value: 'dark' as const, label: '深色', icon: DuotoneMoon },
];

const FONT_SIZE_OPTIONS: FontSizePreset[] = ['sm', 'md', 'lg', 'xl'];
const FONT_FAMILY_OPTIONS: FontFamilyPreset[] = ['sans', 'serif', 'mono'];

const AppearanceSection = ({ embedded = false }: { embedded?: boolean }) => {
  const { theme, resolvedTheme, setTheme, appearance, updateAppearance, resetAppearance } =
    useContext(ThemeContext);

  const isCustomAppearance =
    theme !== 'system' ||
    appearance.fontSize !== DEFAULT_APPEARANCE_PREFERENCES.fontSize ||
    appearance.fontFamily !== DEFAULT_APPEARANCE_PREFERENCES.fontFamily ||
    appearance.reducedMotion !== DEFAULT_APPEARANCE_PREFERENCES.reducedMotion;

  const handleResetAll = () => {
    setTheme('system');
    resetAppearance();
  };

  const body = (
    <>
      {embedded ? (
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">
            自定义配色主题、全局字体大小、阅读字体风格与界面动态效果，所有设置即时生效。
          </p>
          {isCustomAppearance && (
            <button
              type="button"
              onClick={handleResetAll}
              className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-gray-200 bg-white px-2.5 text-xs font-medium text-gray-600 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-[#292929] dark:bg-[#161616] dark:text-gray-400 dark:hover:border-[#3d3d3d] dark:hover:text-gray-100"
            >
              <RotateCcw size={12} />
              恢复默认
            </button>
          )}
        </div>
      ) : (
        <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-3">
            <DuotonePalette
              size={22}
              className="mt-0.5 shrink-0 text-gray-600 dark:text-gray-400"
            />
            <div>
              <h2 className="text-base font-bold text-gray-900 dark:text-white">外观</h2>
              <p className="mt-1 text-xs leading-5 text-gray-500 dark:text-gray-400">
                自定义配色主题、全局字体大小、阅读字体风格与界面动态效果，所有设置即时生效。
              </p>
            </div>
          </div>
          {isCustomAppearance && (
            <button
              type="button"
              onClick={handleResetAll}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-gray-200 bg-white px-2.5 text-xs font-medium text-gray-600 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-[#292929] dark:bg-[#161616] dark:text-gray-400 dark:hover:border-[#3d3d3d] dark:hover:text-gray-100"
            >
              <RotateCcw size={12} />
              恢复默认
            </button>
          )}
        </div>
      )}

      <div className="divide-y divide-gray-200/80 rounded-xl border border-gray-200/85 bg-white dark:divide-[#292929] dark:border-[#292929] dark:bg-[#161616]">
        {/* 主题模式 */}
        <div className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">主题模式</div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              当前生效：{resolvedTheme === 'dark' ? '深色外观' : '浅色外观'}
            </p>
          </div>
          <div
            role="group"
            aria-label="主题模式"
            className="inline-flex shrink-0 items-center rounded-lg border border-gray-200/80 bg-[#f5f5f5] p-0.5 dark:border-[#292929] dark:bg-[#101010]"
          >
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
                    'inline-flex h-8 items-center gap-1.5 rounded-[7px] px-3 text-xs font-medium transition-colors',
                    active
                      ? 'bg-white text-gray-900 shadow-sm dark:bg-[#262626] dark:text-gray-100'
                      : 'text-gray-500 hover:text-gray-900 dark:text-gray-400 dark:hover:text-gray-100',
                  )}
                >
                  <Icon size={15} />
                  <span>{option.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* 字体大小 */}
        <div className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">字体大小</div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              同步缩放全站正文、题干与选项阅读字号（当前：
              {FONT_SIZE_META[appearance.fontSize].bodyLabel}）
            </p>
          </div>
          <div
            role="group"
            aria-label="字体大小"
            className="inline-flex shrink-0 items-center rounded-lg border border-gray-200/80 bg-[#f5f5f5] p-0.5 dark:border-[#292929] dark:bg-[#101010]"
          >
            {FONT_SIZE_OPTIONS.map((sizeKey) => {
              const active = appearance.fontSize === sizeKey;
              return (
                <button
                  key={sizeKey}
                  type="button"
                  onClick={() => updateAppearance({ fontSize: sizeKey })}
                  aria-pressed={active}
                  className={cn(
                    'inline-flex h-8 min-w-[48px] items-center justify-center rounded-[7px] px-2.5 text-xs font-medium transition-colors',
                    active
                      ? 'bg-white text-gray-900 shadow-sm dark:bg-[#262626] dark:text-gray-100'
                      : 'text-gray-500 hover:text-gray-900 dark:text-gray-400 dark:hover:text-gray-100',
                  )}
                >
                  {FONT_SIZE_META[sizeKey].label}
                </button>
              );
            })}
          </div>
        </div>

        {/* 界面与阅读字体 */}
        <div className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">界面字体</div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              {FONT_FAMILY_META[appearance.fontFamily].description}
            </p>
          </div>
          <div
            role="group"
            aria-label="界面字体"
            className="inline-flex shrink-0 items-center rounded-lg border border-gray-200/80 bg-[#f5f5f5] p-0.5 dark:border-[#292929] dark:bg-[#101010]"
          >
            {FONT_FAMILY_OPTIONS.map((familyKey) => {
              const active = appearance.fontFamily === familyKey;
              return (
                <button
                  key={familyKey}
                  type="button"
                  onClick={() => updateAppearance({ fontFamily: familyKey })}
                  aria-pressed={active}
                  className={cn(
                    'inline-flex h-8 min-w-[56px] items-center justify-center rounded-[7px] px-3 text-xs font-medium transition-colors',
                    familyKey === 'serif' && 'font-serif',
                    familyKey === 'mono' && 'font-mono',
                    active
                      ? 'bg-white text-gray-900 shadow-sm dark:bg-[#262626] dark:text-gray-100'
                      : 'text-gray-500 hover:text-gray-900 dark:text-gray-400 dark:hover:text-gray-100',
                  )}
                >
                  {FONT_FAMILY_META[familyKey].label}
                </button>
              );
            })}
          </div>
        </div>

        {/* 减弱动态效果 */}
        <div className="flex items-center justify-between gap-4 px-4 py-3.5">
          <div className="min-w-0">
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">
              减弱动态效果
            </div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              关闭页面切换与卡片进场过渡动画，保持静谧流畅的阅读体验
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={appearance.reducedMotion}
            aria-label="减弱动态效果"
            onClick={() => updateAppearance({ reducedMotion: !appearance.reducedMotion })}
            className={cn(
              'relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition-colors',
              appearance.reducedMotion
                ? 'border-gray-900 bg-gray-900 dark:border-gray-100 dark:bg-gray-100'
                : 'border-gray-300 bg-gray-200 dark:border-[#3d3d3d] dark:bg-[#262626]',
            )}
          >
            <span
              className={cn(
                'inline-block size-4 rounded-full transition-transform',
                appearance.reducedMotion
                  ? 'translate-x-5 bg-white dark:bg-gray-900'
                  : 'translate-x-1 bg-white dark:bg-gray-300',
              )}
            />
          </button>
        </div>
      </div>

      {/* 实时排版预览 */}
      <div className="mt-3.5 rounded-xl border border-gray-200/80 bg-surface px-4 py-3 dark:border-[#292929] dark:bg-[#1c1c1c]">
        <div className="flex items-center justify-between gap-2 text-[11px] font-medium text-gray-400">
          <span>实时排版预览</span>
          <span>
            {FONT_SIZE_META[appearance.fontSize].label} ·{' '}
            {FONT_FAMILY_META[appearance.fontFamily].label}
          </span>
        </div>
        <p className="mt-1.5 text-sm leading-6 text-gray-900 dark:text-gray-100">
          在快速排序算法中，若每次划分都能将数组近似等分，则平均时间复杂度为 O(n log n)。
        </p>
      </div>
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default AppearanceSection;
