import { useEffect, useState } from 'react';
import { Toaster as SonnerToaster } from 'sonner';
import { readToasterTheme, resolveToasterTheme, type ToasterTheme } from './toasterTheme';

function useToasterTheme(): ToasterTheme {
  const [theme, setTheme] = useState<ToasterTheme>(readToasterTheme);

  useEffect(() => {
    if (typeof document === 'undefined') {
      return undefined;
    }

    const root = document.documentElement;
    const syncTheme = () => setTheme(resolveToasterTheme(root));

    syncTheme();

    if (typeof MutationObserver === 'undefined') {
      return undefined;
    }

    const observer = new MutationObserver(syncTheme);
    observer.observe(root, { attributes: true, attributeFilter: ['class'] });

    return () => observer.disconnect();
  }, []);

  return theme;
}

export function Toaster() {
  const theme = useToasterTheme();

  return (
    <SonnerToaster
      theme={theme}
      position="top-right"
      offset={{ top: 52, right: 16 }}
      closeButton
      toastOptions={{
        classNames: {
          toast:
            'font-sans text-xs rounded-card border border-gray-200 bg-white text-gray-900 shadow-popover dark:border-gray-800 dark:bg-[#161616] dark:text-gray-100',
          title: 'font-semibold text-gray-900 dark:text-gray-100',
          description: 'text-gray-500 dark:text-gray-400',
          success:
            'border-gray-200 bg-white text-gray-900 dark:border-gray-800 dark:bg-[#161616] dark:text-gray-100',
          warning:
            'border-amber-200/80 bg-amber-50/90 text-amber-900 dark:border-amber-900/60 dark:bg-amber-950/60 dark:text-amber-200',
          error:
            'border-red-200/80 bg-red-50/90 text-red-800 dark:border-red-900/60 dark:bg-red-950/60 dark:text-red-200',
          closeButton:
            'border-gray-200 bg-white text-gray-500 hover:bg-gray-100 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300 dark:hover:bg-gray-700',
        },
      }}
    />
  );
}
