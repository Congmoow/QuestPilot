import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

export const getDesktopRuntime = (): 'tauri' => 'tauri';

interface BrowserDevMarker {
  active?: boolean;
  mode?: 'mock' | 'http-bridge';
  dbPath?: string;
  reset?: () => void;
}

export const getBrowserDevMode = (): 'mock' | 'http-bridge' | null => {
  if (!import.meta.env.DEV || typeof window === 'undefined') return null;
  const marker = (window as unknown as Record<string, unknown>).__QUESTPILOT_BROWSER_DEV__ as
    | BrowserDevMarker
    | undefined;
  if (marker?.active !== true) return null;
  return marker.mode ?? 'mock';
};

export const getBrowserDevDbPath = (): string | null => {
  if (!import.meta.env.DEV || typeof window === 'undefined') return null;
  const marker = (window as unknown as Record<string, unknown>).__QUESTPILOT_BROWSER_DEV__ as
    | BrowserDevMarker
    | undefined;
  return marker?.active === true && typeof marker.dbPath === 'string' ? marker.dbPath : null;
};

export const isBrowserDevPreview = (): boolean => getBrowserDevMode() !== null;

export const resetBrowserDevPreview = (): void => {
  if (!import.meta.env.DEV || typeof window === 'undefined') return;
  const marker = (window as unknown as Record<string, unknown>).__QUESTPILOT_BROWSER_DEV__ as
    | BrowserDevMarker
    | undefined;
  marker?.reset?.();
  window.location.reload();
};

export const invokeTauriCommand = async <T = unknown>(
  command: string,
  args: Record<string, unknown> = {},
): Promise<T> => {
  return invoke<T>(command, args);
};

export const windowControls = {
  minimize: async (): Promise<void> => getCurrentWindow().minimize(),
  maximize: async (): Promise<void> => getCurrentWindow().toggleMaximize(),
  close: async (): Promise<void> => getCurrentWindow().close(),
  isMaximized: async (): Promise<boolean> => getCurrentWindow().isMaximized(),
};
