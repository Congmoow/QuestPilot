import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

export const getDesktopRuntime = (): 'tauri' => 'tauri';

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
