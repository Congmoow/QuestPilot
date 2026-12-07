import { useState, useEffect, useCallback, type FC } from 'react';
import { Minus, Square, X, Copy } from 'lucide-react';
import { getPublicAssetPath } from '../lib/assets';
import { windowControls } from '../lib/desktopRuntime';
import { cn } from '../lib/utils';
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
        'app-drag flex h-12 shrink-0 select-none items-center justify-between overflow-hidden border-b border-gray-200/90 bg-white dark:border-gray-800 dark:bg-[#111114]',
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
      </div>

      <div className="app-no-drag flex h-full items-center">
        <button
          type="button"
          onClick={handleMinimize}
          className="flex h-full items-center justify-center px-4 text-gray-500 transition-colors hover:bg-gray-100 hover:text-gray-900 dark:text-gray-400 dark:hover:bg-gray-800 dark:hover:text-gray-100"
          title="最小化"
          aria-label="最小化窗口"
        >
          <Minus size={15} strokeWidth={1.7} />
        </button>
        <button
          type="button"
          onClick={handleMaximize}
          className="flex h-full items-center justify-center px-4 text-gray-500 transition-colors hover:bg-gray-100 hover:text-gray-900 dark:text-gray-400 dark:hover:bg-gray-800 dark:hover:text-gray-100"
          title={isMaximized ? '还原' : '最大化'}
          aria-label={isMaximized ? '还原窗口' : '最大化窗口'}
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
          title="关闭"
          aria-label="关闭窗口"
        >
          <X size={15} strokeWidth={1.7} />
        </button>
      </div>
    </div>
  );
};

export default TitleBar;
