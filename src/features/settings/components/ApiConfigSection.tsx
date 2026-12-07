import { Cpu, Globe, Key, RotateCcw, TestTube } from 'lucide-react';
import { DuotoneKey } from '../../../components/MinimalIcons';
import {
  ActionButton,
  Field,
  PasswordInput,
  SelectInput,
  SurfaceCard,
  TextInput,
} from '../../../components/ui';
import { cn } from '../../../lib/utils';
import { useApiConfig } from '../hooks/useApiConfig';
import { AI_PROVIDERS } from '../utils/providers';

const ApiConfigSection = ({ embedded = false }: { embedded?: boolean }) => {
  const {
    provider,
    apiKey,
    setApiKey,
    apiKeyPreview,
    hasSavedApiKey,
    apiUrl,
    setApiUrl,
    modelId,
    setModelId,
    showApiKey,
    setShowApiKey,
    testing,
    saving,
    isDirty,
    currentProvider,
    handleProviderChange,
    handleResetProviderUrl,
    handleSaveApiConfig,
    handleTestConnection,
  } = useApiConfig();

  const canResetUrl = Boolean(currentProvider.url && apiUrl.trim() !== currentProvider.url);

  const body = (
    <>
      {embedded ? (
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">
            支持 OpenAI、Claude、Gemini、DeepSeek、通义千问、智谱等主流 AI 服务，配置后可使用 AI
            智能识别、查重和问答功能。
          </p>
          {isDirty && (
            <span className="rounded-chip border border-gray-300 bg-gray-100 px-2 py-0.5 text-[11px] font-medium text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300">
              有未保存更改
            </span>
          )}
        </div>
      ) : (
        <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-4">
            <div className="ui-icon-tile size-11">
              <DuotoneKey size={22} />
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-base font-bold text-gray-900 dark:text-white">AI API 配置</h2>
                {isDirty && (
                  <span className="rounded-chip border border-gray-300 bg-gray-100 px-2 py-0.5 text-[11px] font-medium text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300">
                    有未保存更改
                  </span>
                )}
              </div>
              <p className="mt-1 max-w-4xl text-xs leading-5 text-gray-500 dark:text-gray-400">
                支持 OpenAI、Claude、Gemini、DeepSeek、通义千问、智谱等主流 AI 服务，配置后可使用 AI
                智能识别、查重和问答功能。
              </p>
            </div>
          </div>
        </div>
      )}

      <div className="grid gap-4">
        <Field
          label={
            <span className="inline-flex items-center gap-2">
              <Globe size={16} />
              AI 服务提供商
            </span>
          }
        >
          <SelectInput value={provider} onChange={(e) => handleProviderChange(e.target.value)}>
            {AI_PROVIDERS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </SelectInput>
        </Field>

        <Field
          label={
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-2">
                <Globe size={16} />
                API 地址
              </span>
              {canResetUrl && (
                <button
                  type="button"
                  onClick={handleResetProviderUrl}
                  className="inline-flex items-center gap-1 text-xs font-medium text-gray-600 hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
                >
                  <RotateCcw size={12} />
                  恢复默认地址
                </button>
              )}
            </div>
          }
          hint={
            provider === 'custom'
              ? '支持 OpenAI 兼容的 API 基础地址（如 https://api.example.com）'
              : '已预填该服务商默认地址，如有代理或中转地址可直接修改'
          }
        >
          <TextInput
            value={apiUrl}
            onChange={(e) => setApiUrl(e.target.value)}
            placeholder={currentProvider.urlPlaceholder}
          />
        </Field>

        <Field
          label={
            <span className="inline-flex items-center gap-2">
              <Key size={16} />
              API Key
            </span>
          }
          hint={
            hasSavedApiKey
              ? `已保存：${apiKeyPreview || '已隐藏'}；留空保存会保留现有 Key`
              : '保存后不会在界面回显完整 Key'
          }
        >
          <PasswordInput
            show={showApiKey}
            onToggleShow={() => setShowApiKey(!showApiKey)}
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            placeholder={
              hasSavedApiKey ? '留空则保留已保存 Key' : currentProvider.apiKeyPlaceholder
            }
          />
        </Field>

        <Field
          label={
            <span className="inline-flex items-center gap-2">
              <Cpu size={16} />
              模型名称
            </span>
          }
          hint={
            currentProvider.models.length > 0
              ? '可直接点击下方推荐模型快速填入，或手动输入其他模型 ID'
              : '请输入目标服务支持的模型 ID，如 gpt-4o'
          }
        >
          <div className="space-y-2.5">
            <TextInput
              value={modelId}
              onChange={(e) => setModelId(e.target.value)}
              placeholder={currentProvider.models[0] || '输入模型 ID，如 gpt-4o'}
            />
            {currentProvider.models.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {currentProvider.models.map((model) => {
                  const selected = modelId.trim() === model;
                  return (
                    <button
                      key={model}
                      type="button"
                      onClick={() => setModelId(model)}
                      className={cn(
                        'rounded-chip border px-2.5 py-1 text-xs font-medium transition-colors',
                        selected
                          ? 'border-gray-900 bg-gray-900 text-white dark:border-gray-100 dark:bg-gray-100 dark:text-gray-900'
                          : 'border-gray-200 bg-gray-50 text-gray-600 hover:border-gray-400 hover:bg-gray-100 hover:text-gray-900 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300 dark:hover:border-gray-500 dark:hover:text-white',
                      )}
                    >
                      {model}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </Field>
      </div>

      <div className="mt-5 space-y-2.5">
        <div className="flex flex-wrap gap-3">
          <ActionButton onClick={handleSaveApiConfig} disabled={saving} loading={saving}>
            保存配置
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={TestTube}
            onClick={handleTestConnection}
            disabled={testing || (!apiKey.trim() && !hasSavedApiKey)}
            loading={testing}
          >
            测试连接
          </ActionButton>
        </div>
        <p className="text-xs text-gray-400 dark:text-gray-500">
          提示：「测试连接」仅用当前表单参数发起探测，不会覆盖已保存配置；API Key
          优先保存在系统密钥库中，不会上传到第三方服务器。
        </p>
      </div>
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default ApiConfigSection;
