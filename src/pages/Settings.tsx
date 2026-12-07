import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import SettingsDialog, { type SettingsTabId } from '../features/settings/components/SettingsDialog';
import { useMigration } from '../features/settings/hooks/useMigration';
import Dashboard from './Dashboard';

/**
 * 兼容直接访问 /#/settings 路由：
 * 后台展示首页工作区，并以悬浮弹窗形式打开系统设置。
 */
const Settings = () => {
  const navigate = useNavigate();
  const { needsExplicitReset } = useMigration();
  const [activeTab, setActiveTab] = useState<SettingsTabId>('api');
  const [userSelectedTab, setUserSelectedTab] = useState(false);

  useEffect(() => {
    if (!userSelectedTab && needsExplicitReset) {
      setActiveTab('migration');
    }
  }, [needsExplicitReset, userSelectedTab]);

  const handleTabChange = (tab: SettingsTabId) => {
    setUserSelectedTab(true);
    setActiveTab(tab);
  };

  return (
    <>
      <Dashboard />
      <SettingsDialog
        open
        activeTab={activeTab}
        onTabChange={handleTabChange}
        onClose={() => navigate('/dashboard', { replace: true })}
      />
    </>
  );
};

export default Settings;
