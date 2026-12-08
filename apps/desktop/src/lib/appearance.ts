export type FontSizePreset = 'sm' | 'md' | 'lg' | 'xl';
export type FontFamilyPreset = 'sans' | 'serif' | 'mono';

export interface AppearancePreferences {
  fontSize: FontSizePreset;
  fontFamily: FontFamilyPreset;
  reducedMotion: boolean;
}

export const DEFAULT_APPEARANCE_PREFERENCES: AppearancePreferences = {
  fontSize: 'md',
  fontFamily: 'sans',
  reducedMotion: false,
};

export const FONT_SIZE_META: Record<
  FontSizePreset,
  { label: string; rootPx: string; bodyLabel: string }
> = {
  sm: { label: '小', rootPx: '14px', bodyLabel: '12.5px 紧凑' },
  md: { label: '标准', rootPx: '16px', bodyLabel: '14px 标准' },
  lg: { label: '大', rootPx: '17.5px', bodyLabel: '15.5px 舒适' },
  xl: { label: '特大', rootPx: '19px', bodyLabel: '17px 大号' },
};

export const FONT_FAMILY_META: Record<FontFamilyPreset, { label: string; description: string }> = {
  sans: { label: '默认', description: '系统无衬线字体，均衡清晰' },
  serif: { label: '衬线', description: '类纸质书刊排版，适合长文阅读' },
  mono: { label: '等宽', description: '代码与公式对齐更工整' },
};

const STORAGE_KEY = 'questpilot.appearance.v1';

const isFontSizePreset = (value: unknown): value is FontSizePreset =>
  value === 'sm' || value === 'md' || value === 'lg' || value === 'xl';

const isFontFamilyPreset = (value: unknown): value is FontFamilyPreset =>
  value === 'sans' || value === 'serif' || value === 'mono';

export function loadAppearancePreferences(): AppearancePreferences {
  if (typeof window === 'undefined') {
    return DEFAULT_APPEARANCE_PREFERENCES;
  }

  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_APPEARANCE_PREFERENCES;
    const parsed = JSON.parse(raw) as Partial<AppearancePreferences>;
    return {
      fontSize: isFontSizePreset(parsed.fontSize)
        ? parsed.fontSize
        : DEFAULT_APPEARANCE_PREFERENCES.fontSize,
      fontFamily: isFontFamilyPreset(parsed.fontFamily)
        ? parsed.fontFamily
        : DEFAULT_APPEARANCE_PREFERENCES.fontFamily,
      reducedMotion:
        typeof parsed.reducedMotion === 'boolean'
          ? parsed.reducedMotion
          : DEFAULT_APPEARANCE_PREFERENCES.reducedMotion,
    };
  } catch {
    return DEFAULT_APPEARANCE_PREFERENCES;
  }
}

export function saveAppearancePreferences(prefs: AppearancePreferences): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // 忽略受限环境存储异常
  }
}

export function applyAppearancePreferences(prefs: AppearancePreferences): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.style.setProperty('--app-root-font-size', FONT_SIZE_META[prefs.fontSize].rootPx);
  root.dataset.fontFamily = prefs.fontFamily;
  root.classList.toggle('reduce-motion', prefs.reducedMotion);
}
