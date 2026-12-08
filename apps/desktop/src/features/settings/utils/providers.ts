export type AiProvider = {
  id: string;
  name: string;
  url: string;
  models: string[];
  urlPlaceholder: string;
  apiKeyPlaceholder: string;
};

export const AI_PROVIDERS: AiProvider[] = [
  {
    id: 'custom',
    name: '自定义（OpenAI 兼容）',
    url: '',
    models: [],
    urlPlaceholder: '请输入 API 地址，如 https://api.example.com',
    apiKeyPlaceholder: '请输入 API Key',
  },
  {
    id: 'openai',
    name: 'OpenAI',
    url: 'https://api.openai.com',
    models: ['gpt-4o', 'gpt-4o-mini', 'gpt-4-turbo', 'gpt-4', 'gpt-3.5-turbo'],
    urlPlaceholder: 'https://api.openai.com',
    apiKeyPlaceholder: '输入 OpenAI API Key',
  },
  {
    id: 'anthropic',
    name: 'Claude (Anthropic)',
    url: 'https://api.anthropic.com',
    models: ['claude-3-5-sonnet-20241022', 'claude-3-5-haiku-20241022', 'claude-3-opus-20240229'],
    urlPlaceholder: 'https://api.anthropic.com',
    apiKeyPlaceholder: '输入 Anthropic API Key',
  },
  {
    id: 'gemini',
    name: 'Google Gemini',
    url: 'https://generativelanguage.googleapis.com',
    models: ['gemini-2.0-flash', 'gemini-1.5-pro', 'gemini-1.5-flash'],
    urlPlaceholder: 'https://generativelanguage.googleapis.com',
    apiKeyPlaceholder: '输入 Gemini API Key',
  },
  {
    id: 'deepseek',
    name: 'DeepSeek',
    url: 'https://api.deepseek.com',
    models: ['deepseek-chat', 'deepseek-reasoner'],
    urlPlaceholder: 'https://api.deepseek.com',
    apiKeyPlaceholder: '输入 DeepSeek API Key',
  },
  {
    id: 'qwen',
    name: '通义千问 (阿里)',
    url: 'https://dashscope.aliyuncs.com/compatible-mode',
    models: ['qwen-turbo', 'qwen-plus', 'qwen-max'],
    urlPlaceholder: 'https://dashscope.aliyuncs.com/compatible-mode',
    apiKeyPlaceholder: '输入 DashScope API Key',
  },
  {
    id: 'zhipu',
    name: '智谱 GLM',
    url: 'https://open.bigmodel.cn/api/paas',
    models: ['glm-4-plus', 'glm-4', 'glm-4-flash'],
    urlPlaceholder: 'https://open.bigmodel.cn/api/paas',
    apiKeyPlaceholder: '输入智谱 API Key',
  },
  {
    id: 'moonshot',
    name: 'Kimi (Moonshot)',
    url: 'https://api.moonshot.cn',
    models: ['moonshot-v1-8k', 'moonshot-v1-32k', 'moonshot-v1-128k'],
    urlPlaceholder: 'https://api.moonshot.cn',
    apiKeyPlaceholder: '输入 Moonshot API Key',
  },
];
