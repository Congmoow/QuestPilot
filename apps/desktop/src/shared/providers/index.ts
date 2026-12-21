export type AiProviderKey =
  | 'openai'
  | 'anthropic'
  | 'gemini'
  | 'deepseek'
  | 'qwen'
  | 'zhipu'
  | 'moonshot'
  | 'doubao'
  | 'minimax'
  | 'baichuan'
  | 'yi'
  | 'groq'
  | 'together'
  | 'siliconflow'
  | 'custom';

export type AiProtocolFamily = 'openai' | 'anthropic' | 'gemini';

export interface AiProviderSpec {
  id: AiProviderKey;
  /** 设置页下拉展示名 */
  name: string;
  /** AI 对话气泡/头像展示名 */
  chatName: string;
  protocol: AiProtocolFamily;
  url: string;
  models: string[];
  urlPlaceholder: string;
  apiKeyPlaceholder: string;
  color: string;
}

/**
 * 全站唯一的 AI 服务商注册表（设置页模板与 AI 对话品牌识别共源，消除 15 vs 8 漂移）。
 */
export const AI_PROVIDER_CATALOG: readonly AiProviderSpec[] = [
  {
    id: 'custom',
    name: '自定义（OpenAI 兼容）',
    chatName: 'AI 助手',
    protocol: 'openai',
    url: '',
    models: [],
    urlPlaceholder: '请输入 API 地址，如 https://api.example.com',
    apiKeyPlaceholder: '请输入 API Key',
    color: '#525252',
  },
  {
    id: 'openai',
    name: 'OpenAI',
    chatName: 'ChatGPT',
    protocol: 'openai',
    url: 'https://api.openai.com',
    models: ['gpt-4o', 'gpt-4o-mini', 'gpt-4-turbo', 'gpt-4', 'gpt-3.5-turbo'],
    urlPlaceholder: 'https://api.openai.com',
    apiKeyPlaceholder: '输入 OpenAI API Key',
    color: '#525252',
  },
  {
    id: 'anthropic',
    name: 'Claude (Anthropic)',
    chatName: 'Claude',
    protocol: 'anthropic',
    url: 'https://api.anthropic.com',
    models: ['claude-3-5-sonnet-20241022', 'claude-3-5-haiku-20241022', 'claude-3-opus-20240229'],
    urlPlaceholder: 'https://api.anthropic.com',
    apiKeyPlaceholder: '输入 Anthropic API Key',
    color: '#525252',
  },
  {
    id: 'gemini',
    name: 'Google Gemini',
    chatName: 'Gemini',
    protocol: 'gemini',
    url: 'https://generativelanguage.googleapis.com',
    models: ['gemini-2.0-flash', 'gemini-1.5-pro', 'gemini-1.5-flash'],
    urlPlaceholder: 'https://generativelanguage.googleapis.com',
    apiKeyPlaceholder: '输入 Gemini API Key',
    color: '#525252',
  },
  {
    id: 'deepseek',
    name: 'DeepSeek',
    chatName: 'DeepSeek',
    protocol: 'openai',
    url: 'https://api.deepseek.com',
    models: ['deepseek-chat', 'deepseek-reasoner'],
    urlPlaceholder: 'https://api.deepseek.com',
    apiKeyPlaceholder: '输入 DeepSeek API Key',
    color: '#525252',
  },
  {
    id: 'qwen',
    name: '通义千问 (阿里)',
    chatName: '通义千问',
    protocol: 'openai',
    url: 'https://dashscope.aliyuncs.com/compatible-mode',
    models: ['qwen-turbo', 'qwen-plus', 'qwen-max'],
    urlPlaceholder: 'https://dashscope.aliyuncs.com/compatible-mode',
    apiKeyPlaceholder: '输入 DashScope API Key',
    color: '#525252',
  },
  {
    id: 'zhipu',
    name: '智谱 GLM',
    chatName: '智谱清言',
    protocol: 'openai',
    url: 'https://open.bigmodel.cn/api/paas',
    models: ['glm-4-plus', 'glm-4', 'glm-4-flash'],
    urlPlaceholder: 'https://open.bigmodel.cn/api/paas',
    apiKeyPlaceholder: '输入智谱 API Key',
    color: '#525252',
  },
  {
    id: 'moonshot',
    name: 'Kimi (Moonshot)',
    chatName: 'Kimi',
    protocol: 'openai',
    url: 'https://api.moonshot.cn',
    models: ['moonshot-v1-8k', 'moonshot-v1-32k', 'moonshot-v1-128k'],
    urlPlaceholder: 'https://api.moonshot.cn',
    apiKeyPlaceholder: '输入 Moonshot API Key',
    color: '#525252',
  },
  {
    id: 'doubao',
    name: '豆包 (火山引擎)',
    chatName: '豆包',
    protocol: 'openai',
    url: 'https://ark.cn-beijing.volces.com/api/v3',
    models: ['doubao-1-5-pro-32k-250115', 'doubao-1-5-lite-32k-250115'],
    urlPlaceholder: 'https://ark.cn-beijing.volces.com/api/v3',
    apiKeyPlaceholder: '输入火山引擎 Ark API Key',
    color: '#525252',
  },
  {
    id: 'minimax',
    name: 'MiniMax',
    chatName: 'MiniMax',
    protocol: 'openai',
    url: 'https://api.minimax.chat/v1',
    models: ['MiniMax-Text-01', 'abab6.5s-chat'],
    urlPlaceholder: 'https://api.minimax.chat/v1',
    apiKeyPlaceholder: '输入 MiniMax API Key',
    color: '#525252',
  },
  {
    id: 'siliconflow',
    name: 'SiliconFlow (硅基流动)',
    chatName: 'SiliconFlow',
    protocol: 'openai',
    url: 'https://api.siliconflow.cn/v1',
    models: ['deepseek-ai/DeepSeek-V3', 'Qwen/Qwen2.5-72B-Instruct'],
    urlPlaceholder: 'https://api.siliconflow.cn/v1',
    apiKeyPlaceholder: '输入 SiliconFlow API Key',
    color: '#525252',
  },
  {
    id: 'groq',
    name: 'Groq',
    chatName: 'Groq',
    protocol: 'openai',
    url: 'https://api.groq.com/openai/v1',
    models: ['llama-3.3-70b-versatile', 'mixtral-8x7b-32768'],
    urlPlaceholder: 'https://api.groq.com/openai/v1',
    apiKeyPlaceholder: '输入 Groq API Key',
    color: '#525252',
  },
  {
    id: 'together',
    name: 'Together AI',
    chatName: 'Together AI',
    protocol: 'openai',
    url: 'https://api.together.xyz/v1',
    models: ['meta-llama/Llama-3.3-70B-Instruct-Turbo'],
    urlPlaceholder: 'https://api.together.xyz/v1',
    apiKeyPlaceholder: '输入 Together API Key',
    color: '#525252',
  },
  {
    id: 'baichuan',
    name: '百川智能',
    chatName: '百川',
    protocol: 'openai',
    url: 'https://api.baichuan-ai.com/v1',
    models: ['Baichuan4', 'Baichuan3-Turbo'],
    urlPlaceholder: 'https://api.baichuan-ai.com/v1',
    apiKeyPlaceholder: '输入百川 API Key',
    color: '#525252',
  },
  {
    id: 'yi',
    name: '零一万物 (Yi)',
    chatName: '零一万物',
    protocol: 'openai',
    url: 'https://api.lingyiwanwu.com/v1',
    models: ['yi-lightning', 'yi-large'],
    urlPlaceholder: 'https://api.lingyiwanwu.com/v1',
    apiKeyPlaceholder: '输入零一万物 API Key',
    color: '#525252',
  },
];

export const AI_PROVIDER_INFO: Record<AiProviderKey, { name: string; color: string }> =
  Object.fromEntries(
    AI_PROVIDER_CATALOG.map((spec) => [spec.id, { name: spec.chatName, color: spec.color }]),
  ) as Record<AiProviderKey, { name: string; color: string }>;

export const isKnownProvider = (provider: string): provider is AiProviderKey => {
  return provider in AI_PROVIDER_INFO;
};

export const getProviderSpec = (provider: string): AiProviderSpec => {
  return AI_PROVIDER_CATALOG.find((item) => item.id === provider) ?? AI_PROVIDER_CATALOG[0];
};

export const providerInfo = (provider: string) => {
  return isKnownProvider(provider) ? AI_PROVIDER_INFO[provider] : AI_PROVIDER_INFO.custom;
};

export const inferProviderFromModel = (modelId: string): AiProviderKey => {
  if (!modelId) return 'custom';
  const model = modelId.toLowerCase();
  if (model.includes('gpt') || model.includes('o1')) return 'openai';
  if (model.includes('claude')) return 'anthropic';
  if (model.includes('gemini')) return 'gemini';
  if (model.includes('deepseek')) return 'deepseek';
  if (model.includes('qwen')) return 'qwen';
  if (model.includes('glm')) return 'zhipu';
  if (model.includes('moonshot') || model.includes('kimi')) return 'moonshot';
  if (model.includes('doubao')) return 'doubao';
  if (model.includes('abab') || model.includes('minimax')) return 'minimax';
  if (model.includes('baichuan')) return 'baichuan';
  if (model.includes('yi-')) return 'yi';
  if (model.includes('llama') || model.includes('mixtral')) return 'groq';
  return 'custom';
};

export const getAiName = (provider: string, modelId: string): string => {
  const actualProvider = provider !== 'custom' ? provider : inferProviderFromModel(modelId);
  return providerInfo(actualProvider).name;
};
