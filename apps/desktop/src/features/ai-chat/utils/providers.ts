export {
  AI_PROVIDER_CATALOG,
  AI_PROVIDER_INFO,
  getAiName,
  getProviderSpec,
  inferProviderFromModel,
  isKnownProvider,
  providerInfo,
  type AiProtocolFamily,
  type AiProviderKey,
  type AiProviderSpec,
} from '../../../shared/providers';

export type AiConfigView = {
  provider: string;
  modelId: string;
};
