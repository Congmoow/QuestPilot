import { commands, type Value as JsonValue } from '@questpilot/bindings';
import {
  ApiConfigSchema,
  ApiConnectionResultSchema,
  DraftDataSchema,
  safeValidate,
} from '../schemas';
import type {
  ApiConfig,
  ApiConnectionResult,
  DraftData,
  LocaleCode,
  PublicApiConfig,
  PublicApiProfile,
  SaveApiProfileInput,
  SuccessResult,
  TestApiConfigInput,
  ThemeType,
} from '../types';

const NullableDraftSchema = DraftDataSchema.nullable();
const toJsonValue = (data: DraftData): JsonValue => JSON.parse(JSON.stringify(data)) as JsonValue;

export const getTheme = async (): Promise<ThemeType> => {
  return (await commands.settingsGetTheme()) as ThemeType;
};

export const setTheme = async (theme: ThemeType): Promise<void> => {
  await commands.settingsSetTheme(theme);
};

export const getLocale = async (): Promise<LocaleCode> => {
  return (await commands.settingsGetLocale()) as LocaleCode;
};

export const setLocale = async (locale: LocaleCode): Promise<void> => {
  await commands.settingsSetLocale(locale);
};

export const getWrongBookThreshold = async (): Promise<number> => {
  return commands.settingsGetWrongBookThreshold();
};

export const setWrongBookThreshold = async (threshold: number): Promise<void> => {
  await commands.settingsSetWrongBookThreshold(threshold);
};

export const getAutoKnowledgeAiEnabled = async (): Promise<boolean> => {
  return commands.settingsGetAutoKnowledgeAiEnabled();
};

export const setAutoKnowledgeAiEnabled = async (enabled: boolean): Promise<boolean> => {
  return commands.settingsSetAutoKnowledgeAiEnabled(enabled);
};

export const saveDraft = async (data: DraftData): Promise<SuccessResult> => {
  return commands.draftSave(toJsonValue(data));
};

export const loadDraft = async (): Promise<DraftData | null> => {
  const raw = await commands.draftLoad();
  return safeValidate(NullableDraftSchema, raw, 'loadDraft');
};

export const clearDraft = async (): Promise<SuccessResult> => {
  return commands.draftClear();
};

export const getApiConfig = async (): Promise<PublicApiConfig> => {
  const raw = await commands.settingsGetApiConfig();
  return safeValidate(ApiConfigSchema, raw, 'getApiConfig');
};

export const setApiConfig = async (config: ApiConfig): Promise<SuccessResult> => {
  return commands.settingsSetApiConfig(config);
};

export const listApiProfiles = async (): Promise<PublicApiProfile[]> => {
  return commands.settingsListApiProfiles();
};

export const saveApiProfile = async (input: SaveApiProfileInput): Promise<PublicApiProfile> => {
  return commands.settingsSaveApiProfile(input);
};

export const activateApiProfile = async (profileId: string): Promise<PublicApiConfig> => {
  const raw = await commands.settingsActivateApiProfile(profileId);
  return safeValidate(ApiConfigSchema, raw, 'activateApiProfile');
};

export const deleteApiProfile = async (profileId: string): Promise<PublicApiProfile[]> => {
  return commands.settingsDeleteApiProfile(profileId);
};

export const testApiConnection = async (
  config?: TestApiConfigInput,
): Promise<ApiConnectionResult> => {
  const raw = await commands.settingsTestApiConnection(config ?? null);
  return safeValidate(ApiConnectionResultSchema, raw, 'testApiConnection');
};
