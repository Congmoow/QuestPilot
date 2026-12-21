import { useState, useEffect, useCallback, type FC } from 'react';
import { Minus, Square, X, Copy, RotateCcw } from 'lucide-react';
import { getPublicAssetPath } from '../lib/assets';
import {
  getBrowserDevDbPath,
  getBrowserDevMode,
  resetBrowserDevPreview,
  windowControls,
} from '../lib/desktopRuntime';
import { cn } from '../lib/utils';
import { useLocale } from '../shared/i18n/locale';
import * as m from '../paraglide/messages.js';
import { BrandLogoMark } from './MinimalIcons';

const BRAND_FONT_FAMILY = 'QuestPilotBrand';
let brandFontLoading: Promise<void> | null = null;

const loadBrandFont = () => {
  if (brandFontLoading || typeof FontFace === 'undefined' || !document.fonts) {
    return brandFontLoading;
  }

  const fonts = [
    new FontFace(
      BRAND_FONT_FAMILY,
      `url("${getPublicAssetPath('/fonts/dancing-script-regular.ttf')}")`,
      {
        style: 'normal',
        weight: '400',
        display: 'swap',
      },
    ),
    new FontFace(
      BRAND_FONT_FAMILY,
      `url("${getPublicAssetPath('/fonts/dancing-script-bold.ttf')}")`,
      {
        style: 'normal',
        weight: '700',
        display: 'swap',
      },
    ),
  ];

  brandFontLoading = Promise.all(fonts.map((font) => font.load()))
    .then((loadedFonts) => {
      loadedFonts.forEach((font) => document.fonts.add(font));
    })
    .catch((error) => {
      console.warn('加载本地品牌字体失败:', error);
      brandFontLoading = null;
    });

  return brandFontLoading;
};

type TitleBarProps = {
  onMaximizedChange?: (maximized: boolean) => void;
};

const TitleBar: FC<TitleBarProps> = ({ onMaximizedChange }) => {
  const { t } = useLocale();
  const [isMaximized, setIsMaximized] = useState(false);

  const updateMaximizedState = useCallback(
    (maximized: boolean) => {
      setIsMaximized(maximized);
      onMaximizedChange?.(maximized);
    },
    [onMaximizedChange],
  );

  useEffect(() => {
    loadBrandFont();
  }, []);

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;

    const checkMaximized = async () => {
      try {
        const maximized = await windowControls.isMaximized();
        updateMaximizedState(maximized);
      } catch (error) {
        console.warn('获取窗口最大化状态失败:', error);
      }
    };
    void checkMaximized();

    const handleResize = () => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        void checkMaximized();
      }, 120);
    };

    window.addEventListener('resize', handleResize);
    return () => {
      window.removeEventListener('resize', handleResize);
      if (timer) clearTimeout(timer);
    };
  }, [updateMaximizedState]);

  const handleMinimize = async () => {
    try {
      await windowControls.minimize();
    } catch (error) {
      console.warn('最小化窗口失败:', error);
    }
  };

  const handleMaximize = async () => {
    try {
      await windowControls.maximize();
      const maximized = await windowControls.isMaximized();
      updateMaximizedState(maximized);
    } catch (error) {
      console.warn('切换窗口最大化状态失败:', error);
    }
  };

  const handleClose = async () => {
    try {
      await windowControls.close();
    } catch (error) {
      console.warn('关闭窗口失败:', error);
    }
  };

  return (
    <div
      data-tauri-drag-region
      onDoubleClick={handleMaximize}
      className={cn(
        'app-drag flex h-12 shrink-0 select-none items-center justify-between overflow-hidden bg-transparent',
        !isMaximized && 'rounded-t-xl',
      )}
    >
      <div className="flex items-center gap-2.5 px-4 text-gray-900 dark:text-gray-100">
        <BrandLogoMark size={26} className="shrink-0" />
        <span
          className="text-[25px] font-bold leading-none text-gray-900 dark:text-gray-100"
          style={{
            fontFamily: `'${BRAND_FONT_FAMILY}', 'Microsoft YaHei', 'PingFang SC', cursive`,
          }}
        >
          QuestPilot
        </span>
        {import.meta.env.DEV && getBrowserDevMode() === 'http-bridge' && (
          <div
            className="app-no-drag ml-2 flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300"
            title={`已连接本地 Rust HTTP 桥 · SQLite: ${getBrowserDevDbPath() ?? ''}`}
          >
            <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
            <span>真实后端桥接 (SQLite)</span>
          </div>
        )}
        {import.meta.env.DEV && getBrowserDevMode() === 'mock' && (
          <div className="app-no-drag ml-2 flex items-center gap-1.5 rounded-full border border-amber-500/30 bg-amber-500/10 px-2.5 py-0.5 text-[11px] font-medium text-amber-700 dark:text-amber-300">
            <span>浏览器预览模式</span>
            <button
              type="button"
              onClick={resetBrowserDevPreview}
              className="inline-flex items-center gap-0.5 rounded px-1 py-0.5 text-amber-800 transition-colors hover:bg-amber-500/20 dark:text-amber-200"
              title="重置浏览器预览示例数据"
            >
              <RotateCcw size={11} />
              <span>重置示例</span>
            </button>
          </div>
        )}
      </div>

      <div className="app-no-drag flex h-full items-center">
        <button
          type="button"
          onClick={handleMinimize}
          className="flex h-full items-center justify-center px-4 text-gray-500 transition-colors hover:bg-black/[0.06] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.08] dark:hover:text-gray-100"
          title={t(m.window_minimize)}
          aria-label={t(m.window_minimize)}
        >
          <Minus size={15} strokeWidth={1.7} />
        </button>
        <button
          type="button"
          onClick={handleMaximize}
          className="flex h-full items-center justify-center px-4 text-gray-500 transition-colors hover:bg-black/[0.06] hover:text-gray-900 dark:text-gray-400 dark:hover:bg-white/[0.08] dark:hover:text-gray-100"
          title={isMaximized ? t(m.window_restore) : t(m.window_maximize)}
          aria-label={isMaximized ? t(m.window_restore) : t(m.window_maximize)}
        >
          {isMaximized ? (
            <Copy size={13} strokeWidth={1.7} />
          ) : (
            <Square size={13} strokeWidth={1.7} />
          )}
        </button>
        <button
          type="button"
          onClick={handleClose}
          className="group flex h-full items-center justify-center px-4 text-gray-500 transition-colors hover:bg-gray-900 hover:text-white dark:text-gray-400 dark:hover:bg-gray-100 dark:hover:text-gray-900"
          title={t(m.window_close)}
          aria-label={t(m.window_close)}
        >
          <X size={15} strokeWidth={1.7} />
        </button>
      </div>
    </div>
  );
};

export default TitleBar;
