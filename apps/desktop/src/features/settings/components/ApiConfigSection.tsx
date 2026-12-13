import { useState } from 'react';
import {
  Check,
  CopyPlus,
  Cpu,
  Globe,
  Key,
  Loader2,
  Plus,
  RotateCcw,
  Server,
  Tag,
  TestTube,
  Trash2,
} from 'lucide-react';
import ConfirmDialog from '../../../components/ConfirmDialog';
import { DuotoneKey } from '../../../components/MinimalIcons';
import {
  ActionButton,
  Field,
  PasswordInput,
  SelectInput,
  SurfaceCard,
  TextInput,
} from '../../../components/ui';
import type { PublicApiProfile } from '../../../api';
import { cn } from '../../../lib/utils';
import { useApiConfig } from '../hooks/useApiConfig';
import { AI_PROVIDERS } from '../utils/providers';
import LocalSemanticModelCard from './LocalSemanticModelCard';

const getProviderLabel = (providerId: string): string => {
  const matched = AI_PROVIDERS.find((p) => p.id === providerId);
  if (!matched) return '自定义';
  return matched.name.split('（')[0].split(' (')[0];
};

const ApiConfigSection = ({ embedded = false }: { embedded?: boolean }) => {
  const {
    profiles,
    loadingProfiles,
    editingProfileId,
    editingProfile,
    profileName,
    setProfileName,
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
    switchingProfileId,
    deletingProfileId,
    isDirty,
    currentProvider,
    handleProviderChange,
    handleResetProviderUrl,
    handleSelectProfile,
    handleStartNewProfile,
    handleCancelNewProfile,
    handleSaveApiConfig,
    handleDeleteProfile,
    handleTestConnection,
  } = useApiConfig();

  const [pendingDelete, setPendingDelete] = useState<PublicApiProfile | null>(null);

  const canResetUrl = Boolean(currentProvider.url && apiUrl.trim() !== currentProvider.url);
  const isCreatingNew = editingProfileId === null;

  const body = (
    <>
      {embedded ? (
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">
            支持保存多套 AI
            服务配置（OpenAI、Claude、Gemini、DeepSeek、通义千问、智谱等），随时一键切换，无需重复填写。
          </p>
          {isDirty && (
            <span className="rounded-chip border border-gray-300 bg-gray-100 px-2 py-0.5 text-[11px] font-medium text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300">
              有未保存更改
            </span>
          )}
        </div>
      ) : (
        <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-3">
            <DuotoneKey size={22} className="mt-0.5 shrink-0 text-gray-600 dark:text-gray-400" />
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
                支持保存多套 AI
                服务配置（OpenAI、Claude、Gemini、DeepSeek、通义千问、智谱等），随时一键切换，无需重复填写。
              </p>
            </div>
          </div>
        </div>
      )}

      {/* 已保存的配置列表（支持一键切换与管理） */}
      <div className="mb-5 rounded-2xl border border-gray-200/90 bg-gray-50/60 p-3.5 dark:border-[#2a2a2a] dark:bg-[#161616]">
        <div className="mb-2.5 flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="text-xs font-semibold text-gray-800 dark:text-gray-200">
              已保存的配置
            </span>
            <span className="rounded-full bg-gray-200/80 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-gray-600 dark:bg-[#262626] dark:text-gray-400">
              {profiles.length}
            </span>
          </div>
          <ActionButton
            size="sm"
            variant={isCreatingNew ? 'primary' : 'secondary'}
            icon={Plus}
            onClick={handleStartNewProfile}
            disabled={saving || Boolean(switchingProfileId)}
          >
            新建配置
          </ActionButton>
        </div>

        {loadingProfiles ? (
          <div className="flex items-center gap-2 py-3 text-xs text-gray-400">
            <Loader2 size={14} className="animate-spin" />
            正在读取已保存配置...
          </div>
        ) : profiles.length === 0 ? (
          <p className="py-2 text-xs text-gray-400 dark:text-gray-500">
            暂未保存配置方案；在下方填写并点击「保存并启用」后，即可随时一键切换。
          </p>
        ) : (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {profiles.map((item) => {
              const isSelected = editingProfileId === item.id;
              const isSwitching = switchingProfileId === item.id;
              const isDeleting = deletingProfileId === item.id;

              return (
                <div
                  key={item.id}
                  data-testid="api-profile-card"
                  className={cn(
                    'group relative flex items-start justify-between gap-2 rounded-xl border px-3 py-2.5 text-left transition-colors',
                    item.isActive
                      ? 'border-gray-900 bg-white shadow-xs dark:border-gray-200 dark:bg-[#1e1e1e]'
                      : isSelected
                        ? 'border-gray-400 bg-white dark:border-gray-500 dark:bg-[#1c1c1c]'
                        : 'border-gray-200/85 bg-white/75 hover:border-gray-300 hover:bg-white dark:border-[#2a2a2a] dark:bg-[#1a1a1a] dark:hover:border-[#3c3c3c] dark:hover:bg-[#1f1f1f]',
                  )}
                >
                  <button
                    type="button"
                    disabled={Boolean(switchingProfileId) || saving || isDeleting}
                    onClick={() => void handleSelectProfile(item)}
                    className="min-w-0 flex-1 cursor-pointer text-left focus:outline-none"
                  >
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-xs font-semibold text-gray-900 dark:text-gray-100">
                        {item.name}
                      </span>
                      {item.isActive && (
                        <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-emerald-100 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300">
                          <Check size={10} />
                          当前使用
                        </span>
                      )}
                      {isSwitching && (
                        <Loader2 size={12} className="shrink-0 animate-spin text-gray-400" />
                      )}
                    </div>
                    <p className="mt-1 truncate text-[11px] text-gray-500 dark:text-gray-400">
                      {getProviderLabel(item.provider)} · {item.modelId || '未设模型'}
                    </p>
                    <p className="mt-0.5 truncate font-mono text-[10px] text-gray-400 dark:text-gray-500">
                      {item.hasApiKey ? item.apiKeyPreview || 'Key 已保存' : '未配置 API Key'}
                    </p>
                  </button>

                  <button
                    type="button"
                    aria-label={`删除配置 ${item.name}`}
                    title="删除该配置"
                    disabled={isDeleting || Boolean(switchingProfileId) || saving}
                    onClick={() => setPendingDelete(item)}
                    className="inline-flex size-6 shrink-0 items-center justify-center rounded-lg text-gray-400 opacity-70 transition-colors hover:bg-red-50 hover:text-red-600 hover:opacity-100 disabled:opacity-30 dark:hover:bg-red-950/40 dark:hover:text-red-400"
                  >
                    {isDeleting ? (
                      <Loader2 size={12} className="animate-spin" />
                    ) : (
                      <Trash2 size={13} />
                    )}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* 配置详情表单 */}
      <div className="mb-3 flex items-center justify-between gap-2">
        <h3 className="text-xs font-semibold text-gray-700 dark:text-gray-300">
          {isCreatingNew
            ? '新建配置方案'
            : `编辑配置：${editingProfile?.name ?? (profileName || '当前方案')}`}
        </h3>
        {isCreatingNew && profiles.length > 0 && (
          <button
            type="button"
            onClick={handleCancelNewProfile}
            className="text-xs font-medium text-gray-500 hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
          >
            返回当前使用配置
          </button>
        )}
      </div>

      <div className="grid gap-4">
        <Field
          label={
            <span className="inline-flex items-center gap-2">
              <Tag size={16} />
              配置名称
            </span>
          }
          hint="方便识别不同用途，如「DeepSeek 刷题」「GPT-4o 识图」；留空将自动按服务商与模型命名"
        >
          <TextInput
            value={profileName}
            onChange={(e) => setProfileName(e.target.value)}
            placeholder="例如：DeepSeek 刷题、GPT-4o 识图（留空自动命名）"
          />
        </Field>

        <Field
          label={
            <span className="inline-flex items-center gap-2">
              <Server size={16} />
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
              ? '支持 OpenAI 兼容的 API 基础地址（如 https://api.example.com 或 https://api.example.com/v1）'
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
              ? `该配置已保存：${apiKeyPreview || '已隐藏'}；留空保存会保留原 Key`
              : '各套配置的 Key 独立保存在系统密钥库中，不会在界面回显完整 Key'
          }
        >
          <PasswordInput
            show={showApiKey}
            onToggleShow={() => setShowApiKey(!showApiKey)}
            value={apiKey}
            onChange={(e) => {
              const nextValue = e.target.value;
              setApiKey(nextValue);
              if (!nextValue) setShowApiKey(false);
            }}
            placeholder={
              hasSavedApiKey ? '留空则保留该配置已保存的 Key' : currentProvider.apiKeyPlaceholder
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
            currentProvider.models[0]
              ? `请输入目标服务支持的模型 ID，如 ${currentProvider.models.join(' / ')}`
              : '请输入目标服务支持的模型 ID，如 gpt-4o'
          }
        >
          <TextInput
            value={modelId}
            onChange={(e) => setModelId(e.target.value)}
            placeholder={currentProvider.models[0] || '输入模型 ID，如 gpt-4o'}
          />
        </Field>
      </div>

      <div className="mt-5 space-y-2.5">
        <div className="flex flex-wrap gap-2.5">
          <ActionButton
            onClick={() => void handleSaveApiConfig()}
            disabled={saving || Boolean(switchingProfileId)}
            loading={saving}
          >
            {isCreatingNew ? '保存并启用' : '保存修改'}
          </ActionButton>
          {!isCreatingNew && (
            <ActionButton
              variant="secondary"
              icon={CopyPlus}
              onClick={() => void handleSaveApiConfig({ saveAsNew: true })}
              disabled={saving || Boolean(switchingProfileId)}
            >
              另存为新配置
            </ActionButton>
          )}
          <ActionButton
            variant="secondary"
            icon={TestTube}
            onClick={() => void handleTestConnection()}
            disabled={testing || (!apiKey.trim() && !hasSavedApiKey)}
            loading={testing}
          >
            测试连接
          </ActionButton>
        </div>
        <p className="text-xs text-gray-400 dark:text-gray-500">
          提示：「另存为新配置」留空 API Key
          时会自动沿用当前方案密钥，方便为同一服务商保存多个模型方案；「测试连接」仅发起探测，不会覆盖已保存配置。
        </p>
      </div>

      <LocalSemanticModelCard />

      <ConfirmDialog
        open={pendingDelete !== null}
        onClose={() => setPendingDelete(null)}
        onConfirm={() => {
          if (pendingDelete) {
            void handleDeleteProfile(pendingDelete.id);
            setPendingDelete(null);
          }
        }}
        title="删除 API 配置"
        message={
          pendingDelete
            ? `确定删除配置「${pendingDelete.name}」吗？该配置对应的密钥也将从系统密钥库中移除。`
            : ''
        }
        confirmText="确认删除"
        type="warning"
      />
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default ApiConfigSection;
