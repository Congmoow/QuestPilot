import { useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import { AI_PROVIDERS } from '../utils/providers';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

const isValidHttpUrl = (raw: string): boolean => {
  try {
    const parsed = new URL(raw);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:';
  } catch {
    return false;
  }
};

type SavedSnapshot = {
  provider: string;
  apiUrl: string;
  modelId: string;
};

const resolveSelectableProvider = (raw?: string | null): string => {
  if (!raw) return 'custom';
  return AI_PROVIDERS.some((p) => p.id === raw) ? raw : 'custom';
};

export const useApiConfig = () => {
  const qc = useQueryClient();
  const [provider, setProvider] = useState('openai');
  const [apiKey, setApiKey] = useState('');
  const [apiKeyPreview, setApiKeyPreview] = useState('');
  const [hasSavedApiKey, setHasSavedApiKey] = useState(false);
  const [apiUrl, setApiUrl] = useState('https://api.openai.com');
  const [modelId, setModelId] = useState('gpt-4o-mini');
  const [showApiKey, setShowApiKey] = useState(false);
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [savedSnapshot, setSavedSnapshot] = useState<SavedSnapshot>({
    provider: 'openai',
    apiUrl: 'https://api.openai.com',
    modelId: 'gpt-4o-mini',
  });

  useEffect(() => {
    const loadConfig = async () => {
      try {
        const config = await api.settings.getApiConfig();
        const loadedProvider = resolveSelectableProvider(config.provider);
        const loadedUrl = config.apiUrl || '';
        const loadedModel = config.modelId || '';
        setApiKey('');
        setApiKeyPreview(config.apiKeyPreview || '');
        setHasSavedApiKey(Boolean(config.hasApiKey || config.apiKey));
        setApiUrl(loadedUrl);
        setModelId(loadedModel);
        setProvider(loadedProvider);
        setSavedSnapshot({
          provider: loadedProvider,
          apiUrl: loadedUrl,
          modelId: loadedModel,
        });
      } catch (error) {
        console.error('加载 API 配置失败:', error);
        toast.error(errorMessage(error, '加载 API 配置失败'));
      }
    };
    loadConfig();
  }, []);

  const currentProvider = AI_PROVIDERS.find((p) => p.id === provider) || AI_PROVIDERS[0];

  const isDirty =
    Boolean(apiKey.trim()) ||
    provider !== savedSnapshot.provider ||
    apiUrl.trim() !== savedSnapshot.apiUrl.trim() ||
    modelId.trim() !== savedSnapshot.modelId.trim();

  const handleProviderChange = (providerId: string) => {
    setProvider(providerId);
    const selected = AI_PROVIDERS.find((p) => p.id === providerId);
    if (selected && selected.url) {
      setApiUrl(selected.url);
      if (selected.models.length > 0) {
        setModelId(selected.models[0]);
      }
    }
  };

  const handleResetProviderUrl = () => {
    if (currentProvider.url) {
      setApiUrl(currentProvider.url);
    }
  };

  const handleSaveApiConfig = async () => {
    const trimmedUrl = apiUrl.trim();
    if (!trimmedUrl || !isValidHttpUrl(trimmedUrl)) {
      toast.error('请输入有效的 API 地址（需以 http:// 或 https:// 开头）');
      return;
    }

    const resolvedModelId = modelId.trim() || currentProvider.models[0] || '';

    setSaving(true);
    try {
      await api.settings.setApiConfig({
        apiKey: apiKey.trim(),
        apiUrl: trimmedUrl,
        modelId: resolvedModelId,
        provider,
      });
      const config = await api.settings.getApiConfig();
      const nextUrl = config.apiUrl || trimmedUrl;
      const nextModel = config.modelId || resolvedModelId;
      const nextProvider = resolveSelectableProvider(config.provider || provider);
      setApiKey('');
      setShowApiKey(false);
      setApiKeyPreview(config.apiKeyPreview || '');
      setHasSavedApiKey(Boolean(config.hasApiKey || config.apiKey));
      setApiUrl(nextUrl);
      setModelId(nextModel);
      setProvider(nextProvider);
      setSavedSnapshot({
        provider: nextProvider,
        apiUrl: nextUrl,
        modelId: nextModel,
      });
      await qc.invalidateQueries({ queryKey: queryKeys.settings.apiConfig() });
      toast.success('API 配置已保存');
    } catch (error) {
      console.error('保存 API 配置失败:', error);
      toast.error(errorMessage(error, '保存 API 配置失败'));
    } finally {
      setSaving(false);
    }
  };

  const handleTestConnection = async () => {
    if (!apiKey.trim() && !hasSavedApiKey) {
      toast.error('请先输入 API Key');
      return;
    }
    const trimmedUrl = apiUrl.trim();
    if (!trimmedUrl || !isValidHttpUrl(trimmedUrl)) {
      toast.error('请先输入有效的 API 地址（需以 http:// 或 https:// 开头）');
      return;
    }

    const resolvedModelId = modelId.trim() || currentProvider.models[0] || '';

    setTesting(true);
    try {
      const result = await api.settings.testApiConnection({
        apiKey: apiKey.trim(),
        apiUrl: trimmedUrl,
        modelId: resolvedModelId,
        provider,
      });
      toast.success(result.message || 'API 连接测试成功');
    } catch (error) {
      toast.error(errorMessage(error, 'API 连接测试失败'));
    } finally {
      setTesting(false);
    }
  };

  return {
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
  };
};
