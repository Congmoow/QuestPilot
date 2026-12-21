import { useState } from 'react';
import { useNavigate, useSearch } from '@tanstack/react-router';
import SettingsDialog from '../features/settings/components/SettingsDialog';
import { useMigration } from '../features/settings/hooks/useMigration';
import type { SettingsTabId } from '../types/navigation';
import Dashboard from './Dashboard';

/**
 * 兼容直接访问 /#/settings 路由：
 * 后台展示首页工作区，并以悬浮弹窗形式打开系统设置。
 */
const Settings = () => {
  const navigate = useNavigate();
  const { tab: urlTab } = useSearch({ from: '/settings' });
  const { needsExplicitReset } = useMigration();
  const [selectedTab, setSelectedTab] = useState<SettingsTabId | null>(null);

  const activeTab: SettingsTabId =
    selectedTab ?? urlTab ?? (needsExplicitReset ? 'migration' : 'api');

  return (
    <>
      <Dashboard />
      <SettingsDialog
        open
        activeTab={activeTab}
        onTabChange={setSelectedTab}
        onClose={() => void navigate({ to: '/dashboard', replace: true })}
      />
    </>
  );
};

export default Settings;
