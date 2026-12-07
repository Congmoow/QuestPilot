import { PageHeader } from '../components/ui';
import ApiConfigSection from '../features/settings/components/ApiConfigSection';
import AppearanceSection from '../features/settings/components/AppearanceSection';
import MigrationSection from '../features/settings/components/MigrationSection';
import PromptsSection from '../features/settings/components/PromptsSection';
import ThresholdSection from '../features/settings/components/ThresholdSection';

const Settings = () => (
  <div className="space-y-6">
    <PageHeader title="系统设置" subtitle="配置 AI 服务、外观主题与练习偏好" />
    <ApiConfigSection />
    <AppearanceSection />
    <ThresholdSection />
    <PromptsSection />
    <MigrationSection />
    <p className="text-xs text-gray-400 dark:text-gray-500">
      说明：API Key
      优先保存在系统密钥库中，并在本地数据库中保留回退存储，不会上传到任何第三方托管服务器。
    </p>
  </div>
);

export default Settings;
