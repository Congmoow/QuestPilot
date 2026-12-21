import { useCallback, useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api, { type PublicApiProfile } from '../../../api';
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
  id: string | null;
  name: string;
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
  const [profiles, setProfiles] = useState<PublicApiProfile[]>([]);
  const [loadingProfiles, setLoadingProfiles] = useState(true);
  const [editingProfileId, setEditingProfileId] = useState<string | null>(null);
  const [profileName, setProfileName] = useState('');
  const [provider, setProvider] = useState('openai');
  const [apiKey, setApiKey] = useState('');
  const [apiKeyPreview, setApiKeyPreview] = useState('');
  const [hasSavedApiKey, setHasSavedApiKey] = useState(false);
  const [apiUrl, setApiUrl] = useState('https://api.openai.com');
  const [modelId, setModelId] = useState('gpt-4o-mini');
  const [showApiKey, setShowApiKey] = useState(false);
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [switchingProfileId, setSwitchingProfileId] = useState<string | null>(null);
  const [deletingProfileId, setDeletingProfileId] = useState<string | null>(null);
  const [savedSnapshot, setSavedSnapshot] = useState<SavedSnapshot>({
    id: null,
    name: '',
    provider: 'openai',
    apiUrl: 'https://api.openai.com',
    modelId: 'gpt-4o-mini',
  });

  const applyProfileToForm = useCallback((profile: PublicApiProfile) => {
    const loadedProvider = resolveSelectableProvider(profile.provider);
    setEditingProfileId(profile.id);
    setProfileName(profile.name);
    setProvider(loadedProvider);
    setApiUrl(profile.apiUrl || '');
    setModelId(profile.modelId || '');
    setApiKey('');
    setShowApiKey(false);
    setApiKeyPreview(profile.apiKeyPreview || '');
    setHasSavedApiKey(Boolean(profile.hasApiKey));
    setSavedSnapshot({
      id: profile.id,
      name: profile.name,
      provider: loadedProvider,
      apiUrl: profile.apiUrl || '',
      modelId: profile.modelId || '',
    });
  }, []);

  const resetToNewProfileForm = useCallback(() => {
    setEditingProfileId(null);
    setProfileName('');
    setProvider('openai');
    setApiUrl('https://api.openai.com');
    setModelId('gpt-4o-mini');
    setApiKey('');
    setShowApiKey(false);
    setApiKeyPreview('');
    setHasSavedApiKey(false);
    setSavedSnapshot({
      id: null,
      name: '',
      provider: 'openai',
      apiUrl: 'https://api.openai.com',
      modelId: 'gpt-4o-mini',
    });
  }, []);

  useEffect(() => {
    let cancelled = false;
    const loadConfig = async () => {
      setLoadingProfiles(true);
      try {
        const list = await api.settings.listApiProfiles();
        if (cancelled) return;
        setProfiles(list);
        if (list.length > 0) {
          const active = list.find((p) => p.isActive) ?? list[0];
          applyProfileToForm(active);
          return;
        }
        const config = await api.settings.getApiConfig();
        if (cancelled) return;
        const loadedProvider = resolveSelectableProvider(config.provider);
        const loadedUrl = config.apiUrl || 'https://api.openai.com';
        const loadedModel = config.modelId || 'gpt-4o-mini';
        setEditingProfileId(null);
        setProfileName('');
        setApiKey('');
        setApiKeyPreview(config.apiKeyPreview || '');
        setHasSavedApiKey(Boolean(config.hasApiKey || config.apiKey));
        setApiUrl(loadedUrl);
        setModelId(loadedModel);
        setProvider(loadedProvider);
        setSavedSnapshot({
          id: null,
          name: '',
          provider: loadedProvider,
          apiUrl: loadedUrl,
          modelId: loadedModel,
        });
      } catch (error) {
        if (!cancelled) {
          console.error('加载 API 配置失败:', error);
          toast.error(errorMessage(error, '加载 API 配置失败'));
        }
      } finally {
        if (!cancelled) setLoadingProfiles(false);
      }
    };
    void loadConfig();
    return () => {
      cancelled = true;
    };
  }, [applyProfileToForm]);

  const currentProvider = AI_PROVIDERS.find((p) => p.id === provider) || AI_PROVIDERS[0];
  const editingProfile = editingProfileId
    ? (profiles.find((p) => p.id === editingProfileId) ?? null)
    : null;

  const isDirty =
    Boolean(apiKey.trim()) ||
    profileName.trim() !== savedSnapshot.name.trim() ||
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

  const handleSelectProfile = async (profile: PublicApiProfile) => {
    if (switchingProfileId || saving || deletingProfileId) return;
    if (profile.isActive) {
      applyProfileToForm(profile);
      return;
    }

    setSwitchingProfileId(profile.id);
    try {
      await api.settings.activateApiProfile(profile.id);
      const refreshed = await api.settings.listApiProfiles();
      setProfiles(refreshed);
      const nextActive = refreshed.find((p) => p.id === profile.id) ?? {
        ...profile,
        isActive: true,
      };
      applyProfileToForm(nextActive);
      await Promise.all([
        qc.invalidateQueries({ queryKey: queryKeys.settings.apiConfig() }),
        qc.invalidateQueries({ queryKey: queryKeys.settings.apiProfiles() }),
      ]);
      toast.success(`已切换至「${nextActive.name}」`);
    } catch (error) {
      console.error('切换 API 配置失败:', error);
      toast.error(errorMessage(error, '切换 API 配置失败'));
    } finally {
      setSwitchingProfileId(null);
    }
  };

  const handleStartNewProfile = () => {
    resetToNewProfileForm();
  };

  const handleCancelNewProfile = () => {
    const active = profiles.find((p) => p.isActive) ?? profiles[0];
    if (active) {
      applyProfileToForm(active);
    }
  };

  const handleSaveApiConfig = async (options?: { saveAsNew?: boolean }) => {
    const trimmedUrl = apiUrl.trim();
    if (!trimmedUrl || !isValidHttpUrl(trimmedUrl)) {
      toast.error('请输入有效的 API 地址（需以 http:// 或 https:// 开头）');
      return;
    }

    const resolvedModelId = modelId.trim() || currentProvider.models[0] || '';
    const saveAsNew = Boolean(options?.saveAsNew);
    const trimmedName = profileName.trim();
    const resolvedName =
      saveAsNew && editingProfile && trimmedName === editingProfile.name
        ? resolvedModelId && resolvedModelId !== editingProfile.modelId
          ? `${currentProvider.name.split(' ')[0]} · ${resolvedModelId}`
          : `${trimmedName}（副本）`
        : trimmedName;

    setSaving(true);
    try {
      const saved = await api.settings.saveApiProfile({
        id: saveAsNew ? null : editingProfileId,
        name: resolvedName,
        provider,
        apiUrl: trimmedUrl,
        modelId: resolvedModelId,
        apiKey: apiKey.trim(),
        copyKeyFromProfileId: saveAsNew && !apiKey.trim() ? editingProfileId : null,
        activate: true,
      });
      const refreshed = await api.settings.listApiProfiles();
      setProfiles(refreshed);
      const target = refreshed.find((p) => p.id === saved.id) ?? saved;
      applyProfileToForm(target);
      await Promise.all([
        qc.invalidateQueries({ queryKey: queryKeys.settings.apiConfig() }),
        qc.invalidateQueries({ queryKey: queryKeys.settings.apiProfiles() }),
      ]);
      toast.success(
        saveAsNew || !editingProfileId
          ? `已保存新配置「${target.name}」并设为当前使用`
          : `配置「${target.name}」已更新`,
      );
    } catch (error) {
      console.error('保存 API 配置失败:', error);
      toast.error(errorMessage(error, '保存 API 配置失败'));
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteProfile = async (profileId: string) => {
    if (deletingProfileId || saving) return;
    setDeletingProfileId(profileId);
    try {
      const remaining = await api.settings.deleteApiProfile(profileId);
      setProfiles(remaining);
      if (remaining.length > 0) {
        const nextActive = remaining.find((p) => p.isActive) ?? remaining[0];
        if (editingProfileId === profileId || !remaining.some((p) => p.id === editingProfileId)) {
          applyProfileToForm(nextActive);
        }
      } else {
        resetToNewProfileForm();
      }
      await Promise.all([
        qc.invalidateQueries({ queryKey: queryKeys.settings.apiConfig() }),
        qc.invalidateQueries({ queryKey: queryKeys.settings.apiProfiles() }),
      ]);
      toast.success('已删除该 API 配置');
    } catch (error) {
      console.error('删除 API 配置失败:', error);
      toast.error(errorMessage(error, '删除 API 配置失败'));
    } finally {
      setDeletingProfileId(null);
    }
  };

  const handleTestConnection = async () => {
    const trimmedKey = apiKey.trim();
    if (!trimmedKey && !hasSavedApiKey) {
      toast.error('请先输入 API Key');
      return;
    }
    const trimmedUrl = apiUrl.trim();
    if (!trimmedUrl || !isValidHttpUrl(trimmedUrl)) {
      toast.error('请先输入有效的 API 地址（需以 http:// 或 https:// 开头）');
      return;
    }
    // 安全约束：修改了 API 域名时必须显式提供新 Key，避免把已保存密钥发送到其他站点
    if (!trimmedKey && savedSnapshot.apiUrl) {
      let savedOrigin: string | null = null;
      try {
        savedOrigin = new URL(savedSnapshot.apiUrl).origin;
      } catch {
        savedOrigin = null;
      }
      if (savedOrigin && new URL(trimmedUrl).origin !== savedOrigin) {
        toast.error('API 地址域名已变更，为保护已保存密钥，请先输入该地址对应的 API Key 再测试');
        return;
      }
    }

    const resolvedModelId = modelId.trim() || currentProvider.models[0] || '';

    setTesting(true);
    try {
      const result = await api.settings.testApiConnection({
        apiKey: trimmedKey,
        apiUrl: trimmedUrl,
        modelId: resolvedModelId,
        provider,
        profileId: editingProfileId,
      });
      toast.success(result.message || 'API 连接测试成功');
    } catch (error) {
      toast.error(errorMessage(error, 'API 连接测试失败'));
    } finally {
      setTesting(false);
    }
  };

  return {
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
  };
};
