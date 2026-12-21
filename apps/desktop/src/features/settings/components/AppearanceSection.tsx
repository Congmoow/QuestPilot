import { useContext } from 'react';
import { ArrowUp, Globe, RefreshCw, RotateCcw } from 'lucide-react';
import {
  DuotoneMonitor,
  DuotoneMoon,
  DuotonePalette,
  DuotoneSun,
} from '../../../components/MinimalIcons';
import { ThemeContext } from '../../../shared/theme/ThemeContext';
import { useAppUi } from '../../../shared/ui/AppUiContext';
import { ActionButton, SurfaceCard } from '../../../components/ui';
import { useAppUpdater } from '../../../entities/updater/useAppUpdater';
import {
  DEFAULT_APPEARANCE_PREFERENCES,
  FONT_FAMILY_META,
  FONT_SIZE_META,
  type FontFamilyPreset,
  type FontSizePreset,
} from '../../../lib/appearance';
import { cn } from '../../../lib/utils';
import * as m from '../../../paraglide/messages';
import { useLocale } from '../../../shared/i18n/locale';
import type { LocaleCode } from '../../../api';

const FONT_SIZE_OPTIONS: FontSizePreset[] = ['sm', 'md', 'lg', 'xl'];
const FONT_FAMILY_OPTIONS: FontFamilyPreset[] = ['sans', 'serif', 'mono'];
const LOCALE_OPTIONS: Array<{ value: LocaleCode; label: string }> = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en', label: 'English' },
];

const AppearanceSection = ({ embedded = false }: { embedded?: boolean }) => {
  const { locale, setLocale, t } = useLocale();
  const { theme, resolvedTheme, setTheme, appearance, updateAppearance, resetAppearance } =
    useContext(ThemeContext);
  const { openUpdateDialog } = useAppUi();
  const { updateInfo, hasUpdate, checking: checkingUpdate, checkForUpdate } = useAppUpdater();

  const themeOptions = [
    { value: 'system' as const, label: t(m.settings_theme_system), icon: DuotoneMonitor },
    { value: 'light' as const, label: t(m.settings_theme_light), icon: DuotoneSun },
    { value: 'dark' as const, label: t(m.settings_theme_dark), icon: DuotoneMoon },
  ];

  const isCustomAppearance =
    theme !== 'system' ||
    locale !== 'zh-CN' ||
    appearance.fontSize !== DEFAULT_APPEARANCE_PREFERENCES.fontSize ||
    appearance.fontFamily !== DEFAULT_APPEARANCE_PREFERENCES.fontFamily ||
    appearance.reducedMotion !== DEFAULT_APPEARANCE_PREFERENCES.reducedMotion;

  const handleResetAll = () => {
    setTheme('system');
    void setLocale('zh-CN');
    resetAppearance();
  };

  const body = (
    <>
      {embedded ? (
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">
            {t(m.settings_appearance_desc)}
          </p>
          {isCustomAppearance && (
            <button
              type="button"
              onClick={handleResetAll}
              className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-gray-200 bg-white px-2.5 text-xs font-medium text-gray-600 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-[#292929] dark:bg-[#161616] dark:text-gray-400 dark:hover:border-[#3d3d3d] dark:hover:text-gray-100"
            >
              <RotateCcw size={12} />
              {t(m.settings_reset_default)}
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
              <h2 className="text-base font-bold text-gray-900 dark:text-white">
                {t(m.settings_tab_appearance)}
              </h2>
              <p className="mt-1 text-xs leading-5 text-gray-500 dark:text-gray-400">
                {t(m.settings_appearance_desc)}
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
              {t(m.settings_reset_default)}
            </button>
          )}
        </div>
      )}

      <div className="divide-y divide-gray-200/80 rounded-xl border border-gray-200/85 bg-white dark:divide-[#292929] dark:border-[#292929] dark:bg-[#161616]">
        {/* 界面语言（Paraglide JS 2 实时双语切换） */}
        <div className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 text-sm font-semibold text-gray-900 dark:text-gray-100">
              <Globe size={15} className="text-gray-500 dark:text-gray-400" />
              <span>{t(m.settings_language_label)}</span>
            </div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              {t(m.settings_language_desc)}
            </p>
          </div>
          <div
            role="group"
            aria-label={t(m.settings_language_label)}
            className="inline-flex shrink-0 items-center rounded-lg border border-gray-200/80 bg-[#f5f5f5] p-0.5 dark:border-[#292929] dark:bg-[#101010]"
          >
            {LOCALE_OPTIONS.map((option) => {
              const active = locale === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  onClick={() => void setLocale(option.value)}
                  aria-pressed={active}
                  className={cn(
                    'inline-flex h-8 min-w-[72px] items-center justify-center rounded-[7px] px-3 text-xs font-medium transition-colors',
                    active
                      ? 'bg-white text-gray-900 shadow-sm dark:bg-[#262626] dark:text-gray-100'
                      : 'text-gray-500 hover:text-gray-900 dark:text-gray-400 dark:hover:text-gray-100',
                  )}
                >
                  {option.label}
                </button>
              );
            })}
          </div>
        </div>

        {/* 主题模式 */}
        <div className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">
              {t(m.settings_theme_label)}
            </div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              {resolvedTheme === 'dark'
                ? t(m.settings_theme_active_dark)
                : t(m.settings_theme_active_light)}
            </p>
          </div>
          <div
            role="group"
            aria-label={t(m.settings_theme_label)}
            className="inline-flex shrink-0 items-center rounded-lg border border-gray-200/80 bg-[#f5f5f5] p-0.5 dark:border-[#292929] dark:bg-[#101010]"
          >
            {themeOptions.map((option) => {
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
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">
              {t(m.settings_font_size_label)}
            </div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              {FONT_SIZE_META[appearance.fontSize].bodyLabel}
            </p>
          </div>
          <div
            role="group"
            aria-label={t(m.settings_font_size_label)}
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
            <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">
              {t(m.settings_font_family_label)}
            </div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              {FONT_FAMILY_META[appearance.fontFamily].description}
            </p>
          </div>
          <div
            role="group"
            aria-label={t(m.settings_font_family_label)}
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
              {t(m.settings_reduce_motion_label)}
            </div>
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
              {t(m.settings_reduce_motion_desc)}
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={appearance.reducedMotion}
            aria-label={t(m.settings_reduce_motion_label)}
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
          <span>{t(m.settings_preview_label)}</span>
          <span>
            {FONT_SIZE_META[appearance.fontSize].label} ·{' '}
            {FONT_FAMILY_META[appearance.fontFamily].label}
          </span>
        </div>
        <p className="mt-1.5 text-sm leading-6 text-gray-900 dark:text-gray-100">
          {locale === 'en'
            ? 'In Quicksort, when each partition splits the array evenly, the average time complexity is O(n log n).'
            : '在快速排序算法中，若每次划分都能将数组近似等分，则平均时间复杂度为 O(n log n)。'}
        </p>
      </div>

      {/* 软件版本与在线更新 */}
      <div className="mt-3.5 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-gray-200/80 bg-surface px-4 py-3 dark:border-[#292929] dark:bg-[#1c1c1c]">
        <div className="min-w-0">
          <div className="flex items-center gap-2 text-sm font-semibold text-gray-900 dark:text-gray-100">
            <span>软件版本</span>
            <span className="rounded-full bg-gray-100 px-2 py-0.5 text-[11px] font-medium tabular-nums text-gray-600 dark:bg-[#262626] dark:text-gray-300">
              v{updateInfo?.currentVersion || '2.0.0-beta.3'}
            </span>
          </div>
          <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
            {hasUpdate && updateInfo
              ? `发现新版本 v${updateInfo.latestVersion}，可直接一键下载更新`
              : '自动检测 GitHub Releases 新版本，支持应用内直接更新'}
          </p>
        </div>
        <div className="flex items-center gap-2">
          {hasUpdate && updateInfo && (
            <ActionButton size="sm" variant="success" icon={ArrowUp} onClick={openUpdateDialog}>
              更新至 v{updateInfo.latestVersion}
            </ActionButton>
          )}
          <ActionButton
            size="sm"
            variant="secondary"
            icon={RefreshCw}
            loading={checkingUpdate}
            disabled={checkingUpdate}
            onClick={() => {
              void checkForUpdate({ silent: false }).then((res) => {
                if (res?.hasUpdate) openUpdateDialog();
              });
            }}
          >
            检查更新
          </ActionButton>
        </div>
      </div>
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default AppearanceSection;
