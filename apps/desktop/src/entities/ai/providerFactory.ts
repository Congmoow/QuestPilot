import type { LanguageModel } from 'ai';
import type { AiRuntimeTarget } from '../../api';
import { createTauriProxyFetch, type ProxyFetchTransport } from './proxyFetch';

const PROXY_MANAGED_API_KEY_PLACEHOLDER = 'qp-proxy-managed';
const VERSION_SEGMENT_RE = /\/v\d+$/i;

export function normalizeOpenAiBaseUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim().replace(/\/+$/, '');
  if (!trimmed) return 'https://api.openai.com/v1';
  if (trimmed.endsWith('/chat/completions')) {
    return trimmed.slice(0, -'/chat/completions'.length);
  }
  if (VERSION_SEGMENT_RE.test(trimmed)) {
    return trimmed;
  }
  return `${trimmed}/v1`;
}

export function normalizeAnthropicBaseUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim().replace(/\/+$/, '');
  if (!trimmed) return 'https://api.anthropic.com/v1';
  if (trimmed.endsWith('/messages')) {
    return trimmed.slice(0, -'/messages'.length);
  }
  if (VERSION_SEGMENT_RE.test(trimmed)) {
    return trimmed;
  }
  return `${trimmed}/v1`;
}

export function normalizeGeminiBaseUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim().replace(/\/+$/, '');
  if (!trimmed) return 'https://generativelanguage.googleapis.com/v1beta';
  if (/\/v1beta$/i.test(trimmed) || /\/v1$/i.test(trimmed)) {
    return trimmed;
  }
  return `${trimmed}/v1beta`;
}

/**
 * 按当前激活目标按需懒加载对应 Vercel AI SDK Provider，并绑定 Rust 密钥安全流式代理 `fetch`。
 * 动态 import 保证首屏 JS 体积零增长。
 */
export async function createProxyLanguageModel(
  target: AiRuntimeTarget,
  options: { timeoutSecs?: number; transport?: ProxyFetchTransport } = {},
): Promise<LanguageModel> {
  const proxyFetch = createTauriProxyFetch(options);
  const modelId = target.modelId.trim() || 'gpt-4o-mini';

  if (target.provider === 'anthropic') {
    const { createAnthropic } = await import('@ai-sdk/anthropic');
    const anthropic = createAnthropic({
      baseURL: normalizeAnthropicBaseUrl(target.apiUrl),
      apiKey: PROXY_MANAGED_API_KEY_PLACEHOLDER,
      fetch: proxyFetch,
    });
    return anthropic(modelId);
  }

  if (target.provider === 'gemini') {
    const { createGoogleGenerativeAI } = await import('@ai-sdk/google');
    const google = createGoogleGenerativeAI({
      baseURL: normalizeGeminiBaseUrl(target.apiUrl),
      apiKey: PROXY_MANAGED_API_KEY_PLACEHOLDER,
      fetch: proxyFetch,
    });
    return google(modelId);
  }

  const { createOpenAICompatible } = await import('@ai-sdk/openai-compatible');
  const compat = createOpenAICompatible({
    name: 'questpilot-compat',
    baseURL: normalizeOpenAiBaseUrl(target.apiUrl),
    apiKey: PROXY_MANAGED_API_KEY_PLACEHOLDER,
    fetch: proxyFetch,
  });
  return compat.chatModel(modelId);
}
