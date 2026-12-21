import { createContext, useContext } from 'react';
import type { SettingsTabId } from '../../types/navigation';

export type AppUiContextValue = {
  openSettings: (tab?: SettingsTabId) => void;
  openUpdateDialog: () => void;
};

export const AppUiContext = createContext<AppUiContextValue>({
  openSettings: () => {},
  openUpdateDialog: () => {},
});

export function useAppUi(): AppUiContextValue {
  return useContext(AppUiContext);
}
