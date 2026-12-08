import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  applyAppearancePreferences,
  DEFAULT_APPEARANCE_PREFERENCES,
  FONT_SIZE_META,
  loadAppearancePreferences,
  saveAppearancePreferences,
} from '../../../src/lib/appearance';

describe('appearance preferences', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('无本地存储时返回默认外观配置', () => {
    expect(loadAppearancePreferences()).toEqual(DEFAULT_APPEARANCE_PREFERENCES);
  });

  it('持久化读写并自动回退非法字段值', () => {
    const store = new Map<string, string>();
    vi.stubGlobal('window', {
      localStorage: {
        getItem: (key: string) => store.get(key) ?? null,
        setItem: (key: string, val: string) => store.set(key, val),
      },
    });

    saveAppearancePreferences({ fontSize: 'lg', fontFamily: 'serif', reducedMotion: true });
    expect(loadAppearancePreferences()).toEqual({
      fontSize: 'lg',
      fontFamily: 'serif',
      reducedMotion: true,
    });

    store.set(
      'questpilot.appearance.v1',
      JSON.stringify({ fontSize: 'giant', fontFamily: 'comic', reducedMotion: 'yes' }),
    );
    expect(loadAppearancePreferences()).toEqual(DEFAULT_APPEARANCE_PREFERENCES);
  });

  it('applyAppearancePreferences 正确写入根节点字号、字体属性与减弱动效类', () => {
    const props = new Map<string, string>();
    const classes = new Set<string>();
    const dataset: Record<string, string> = {};

    vi.stubGlobal('document', {
      documentElement: {
        style: { setProperty: (k: string, v: string) => props.set(k, v) },
        dataset,
        classList: {
          toggle: (token: string, force?: boolean) => {
            if (force) classes.add(token);
            else classes.delete(token);
            return classes.has(token);
          },
        },
      },
    });

    applyAppearancePreferences({ fontSize: 'xl', fontFamily: 'mono', reducedMotion: true });
    expect(props.get('--app-root-font-size')).toBe(FONT_SIZE_META.xl.rootPx);
    expect(dataset.fontFamily).toBe('mono');
    expect(classes.has('reduce-motion')).toBe(true);

    applyAppearancePreferences({ fontSize: 'sm', fontFamily: 'sans', reducedMotion: false });
    expect(props.get('--app-root-font-size')).toBe(FONT_SIZE_META.sm.rootPx);
    expect(dataset.fontFamily).toBe('sans');
    expect(classes.has('reduce-motion')).toBe(false);
  });
});
