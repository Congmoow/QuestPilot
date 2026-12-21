import { AI_PROVIDER_CATALOG, type AiProviderSpec } from '../../../shared/providers';

export type AiProvider = AiProviderSpec;

export const AI_PROVIDERS: readonly AiProvider[] = AI_PROVIDER_CATALOG;
