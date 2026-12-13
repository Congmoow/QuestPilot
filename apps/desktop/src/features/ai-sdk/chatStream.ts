import type { ModelMessage } from 'ai';
import api, {
  type AiChatContextOptions,
  type AiMessage,
  type AiStudyContextSummary,
} from '../../api';
import { createProxyLanguageModel } from './providerFactory';
import type { ProxyFetchTransport } from './proxyFetch';

const MAX_CHAT_FILE_CHARS = 32_000;

export interface StreamAiChatOptions {
  messages: AiMessage[];
  promptId?: number | null;
  contextOptions?: AiChatContextOptions | null;
  abortSignal?: AbortSignal;
  transport?: ProxyFetchTransport;
  onTextDelta?: (delta: string, accumulated: string) => void;
  onReasoningDelta?: (delta: string, accumulated: string) => void;
}

export interface StreamAiChatResult {
  content: string;
  reasoning: string;
  aborted: boolean;
  contextSummary?: AiStudyContextSummary;
}

export function isAbortError(error: unknown): boolean {
  if (!error) return false;
  if (error instanceof DOMException && error.name === 'AbortError') return true;
  if (error instanceof Error) {
    if (error.name === 'AbortError') return true;
    const lower = error.message.toLowerCase();
    return lower.includes('abort') || error.message.includes('已取消');
  }
  return false;
}

function buildUserTextWithFiles(message: AiMessage): string {
  const parts: string[] = [];
  const trimmed = message.content.trim();
  if (trimmed) {
    parts.push(trimmed);
  }

  if (message.files && message.files.length > 0) {
    for (const file of message.files) {
      const name = file.name.trim() || '未命名文件';
      const raw = file.content.trim();
      const snippet =
        raw.length > MAX_CHAT_FILE_CHARS
          ? `${raw.slice(0, MAX_CHAT_FILE_CHARS)}\n…（文件内容较长，已截断至前 ${MAX_CHAT_FILE_CHARS} 字符）`
          : raw;
      parts.push(`【附件文件：${name}】\n${snippet}`);
    }
  }

  let combined = parts.join('\n\n');
  if (!combined) {
    if (message.images && message.images.length > 0) {
      combined = '请结合我上传的图片内容进行分析与解答。';
    } else if (message.files && message.files.length > 0) {
      combined = '请阅读我上传的文件内容并进行分析与解答。';
    }
  }
  return combined;
}

export function toAiSdkModelMessages(messages: AiMessage[]): ModelMessage[] {
  return messages.map((message): ModelMessage => {
    if (message.role === 'assistant') {
      return {
        role: 'assistant',
        content: message.content,
      };
    }

    const combinedText = buildUserTextWithFiles(message);
    const images = message.images ?? [];
    if (images.length === 0) {
      return {
        role: 'user',
        content: combinedText,
      };
    }

    const contentParts: Array<
      { type: 'text'; text: string } | { type: 'image'; image: string; mediaType?: string }
    > = [{ type: 'text', text: combinedText }];

    for (const img of images) {
      const dataUrl = img.data.startsWith('data:')
        ? img.data
        : `data:${img.mimeType || 'image/png'};base64,${img.data}`;
      contentParts.push({
        type: 'image',
        image: dataUrl,
        mediaType: img.mimeType || 'image/png',
      });
    }

    return {
      role: 'user',
      content: contentParts,
    };
  });
}

function enrichStreamError(error: unknown, hasImages: boolean): Error {
  const raw = error instanceof Error ? error.message : String(error || 'AI 回复失败');
  if (hasImages) {
    const lower = raw.toLowerCase();
    if (
      lower.includes('image_url') ||
      lower.includes('vision') ||
      lower.includes('multimodal') ||
      lower.includes('unknown variant') ||
      lower.includes('does not support image')
    ) {
      return new Error(
        `当前配置的模型可能不支持图片视觉输入，请切换至支持多模态视觉的模型（如 GPT-4o、Claude 3.5/4、Gemini、Qwen-VL 等）。原始错误：${raw}`,
      );
    }
  }
  return error instanceof Error ? error : new Error(raw);
}

/**
 * 通过 Rust 密钥安全流式代理 + Vercel AI SDK `streamText` 执行流式 AI 对话。
 * 保留自动回退到非流式 `api.ai.chat` 的兼容路径（如未 mock 流式代理的轻量测试环境）。
 */
export async function streamAiChat(options: StreamAiChatOptions): Promise<StreamAiChatResult> {
  const {
    messages,
    promptId,
    contextOptions,
    abortSignal,
    transport,
    onTextDelta,
    onReasoningDelta,
  } = options;

  const prepared = await api.ai.prepareChatContext(
    messages,
    promptId ?? null,
    contextOptions ?? null,
  );

  // 若处于仅 mock 传统 `ai_chat` 的测试环境（未返回运行目标），平滑降级到传统接口
  if (!prepared || !prepared.apiUrl) {
    const legacy = await api.ai.chat(messages, promptId ?? null, contextOptions ?? null);
    const content = legacy.message || legacy.content || '抱歉，我无法理解您的问题。';
    onTextDelta?.(content, content);
    return {
      content,
      reasoning: '',
      aborted: false,
      contextSummary: legacy.contextSummary,
    };
  }

  const hasImages = messages.some((m) => Array.isArray(m.images) && m.images.length > 0);
  const [{ streamText }, model] = await Promise.all([
    import('ai'),
    createProxyLanguageModel(
      {
        provider: prepared.provider,
        apiUrl: prepared.apiUrl,
        modelId: prepared.modelId,
      },
      { timeoutSecs: hasImages ? 180 : 120, transport },
    ),
  ]);

  let content = '';
  let reasoning = '';
  let streamError: unknown = null;

  try {
    const result = streamText({
      model,
      system: prepared.systemPrompt,
      messages: toAiSdkModelMessages(messages),
      temperature: 0.7,
      maxOutputTokens: 4096,
      abortSignal,
      onError: ({ error }) => {
        streamError = error;
      },
    });

    for await (const part of result.fullStream) {
      if (abortSignal?.aborted) {
        return {
          content,
          reasoning,
          aborted: true,
          contextSummary: prepared.contextSummary,
        };
      }
      if (part.type === 'text-delta' && part.text) {
        content += part.text;
        onTextDelta?.(part.text, content);
      } else if (part.type === 'reasoning-delta' && part.text) {
        reasoning += part.text;
        onReasoningDelta?.(part.text, reasoning);
      } else if (part.type === 'error') {
        streamError = part.error;
      }
    }
  } catch (err) {
    if (abortSignal?.aborted || isAbortError(err)) {
      return {
        content,
        reasoning,
        aborted: true,
        contextSummary: prepared.contextSummary,
      };
    }
    throw enrichStreamError(err, hasImages);
  }

  if (abortSignal?.aborted) {
    return {
      content,
      reasoning,
      aborted: true,
      contextSummary: prepared.contextSummary,
    };
  }

  if (streamError && !content.trim()) {
    throw enrichStreamError(streamError, hasImages);
  }

  if (!content.trim()) {
    content = '抱歉，模型本次未返回有效文本内容，请稍后重试。';
    onTextDelta?.(content, content);
  }

  return {
    content,
    reasoning,
    aborted: false,
    contextSummary: prepared.contextSummary,
  };
}
