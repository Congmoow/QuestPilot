import type { ModelMessage } from 'ai';
import api, {
  type AiChatContextOptions,
  type AiMessage,
  type AiStudyContextSummary,
} from '../../api';
import {
  createAiStudyTools,
  describeToolCall,
  summarizeToolResult,
  type AiChatToolTrace,
} from './chatTools';
import { createProxyLanguageModel } from './providerFactory';
import type { ProxyFetchTransport } from './proxyFetch';

const MAX_CHAT_FILE_CHARS = 32_000;
const MAX_TOOL_STEPS = 5;

export type { AiChatToolTrace };

export interface StreamAiChatOptions {
  messages: AiMessage[];
  promptId?: number | null;
  contextOptions?: AiChatContextOptions | null;
  enableTools?: boolean;
  abortSignal?: AbortSignal;
  transport?: ProxyFetchTransport;
  onTextDelta?: (delta: string, accumulated: string) => void;
  onReasoningDelta?: (delta: string, accumulated: string) => void;
  onToolTracesChange?: (traces: AiChatToolTrace[]) => void;
}

export interface StreamAiChatResult {
  content: string;
  reasoning: string;
  aborted: boolean;
  contextSummary?: AiStudyContextSummary;
  toolTraces: AiChatToolTrace[];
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

function isToolUnsupportedError(error: unknown): boolean {
  if (!error) return false;
  const raw = error instanceof Error ? error.message : String(error);
  const lower = raw.toLowerCase();
  const mentionsTools =
    lower.includes('tool') ||
    lower.includes('function_call') ||
    lower.includes('function call') ||
    lower.includes('functions');
  const indicatesUnsupported =
    lower.includes('not support') ||
    lower.includes('unsupported') ||
    lower.includes('not allowed') ||
    lower.includes('does not support') ||
    lower.includes('unknown field') ||
    lower.includes('invalid_request_error') ||
    lower.includes('unrecognized');
  return mentionsTools && indicatesUnsupported;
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
 * 默认挂载 4 个本地只读题库工具（`stopWhen: stepCountIs(5)`）；
 * 若遇不支持 Tool Calling 的旧接口或中转站，自动降级为混合预检索纯文本流式模式。
 */
export async function streamAiChat(options: StreamAiChatOptions): Promise<StreamAiChatResult> {
  const {
    messages,
    promptId,
    contextOptions,
    enableTools = true,
    abortSignal,
    transport,
    onTextDelta,
    onReasoningDelta,
    onToolTracesChange,
  } = options;

  const baseContextEnabled = contextOptions?.enabled ?? true;
  const toolsRequested = enableTools && baseContextEnabled;

  const prepared = await api.ai.prepareChatContext(messages, promptId ?? null, {
    enabled: baseContextEnabled,
    bankId: contextOptions?.bankId ?? null,
    includeMatchedQuestions: toolsRequested
      ? false
      : (contextOptions?.includeMatchedQuestions ?? true),
    toolsEnabled: toolsRequested,
  });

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
      toolTraces: [],
    };
  }

  const hasImages = messages.some((m) => Array.isArray(m.images) && m.images.length > 0);
  const [{ streamText, stepCountIs }, model] = await Promise.all([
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

  const modelMessages = toAiSdkModelMessages(messages);

  const runStream = async (
    systemPrompt: string,
    withTools: boolean,
  ): Promise<{
    content: string;
    reasoning: string;
    aborted: boolean;
    toolTraces: AiChatToolTrace[];
    streamError: unknown;
  }> => {
    let content = '';
    let reasoning = '';
    let streamError: unknown = null;
    const traces: AiChatToolTrace[] = [];

    const upsertTrace = (next: AiChatToolTrace) => {
      const idx = traces.findIndex((t) => t.toolCallId === next.toolCallId);
      if (idx >= 0) {
        traces[idx] = next;
      } else {
        traces.push(next);
      }
      onToolTracesChange?.([...traces]);
    };

    try {
      const result = withTools
        ? streamText({
            model,
            system: systemPrompt,
            messages: modelMessages,
            tools: createAiStudyTools(),
            stopWhen: stepCountIs(MAX_TOOL_STEPS),
            temperature: 0.7,
            maxOutputTokens: 4096,
            abortSignal,
            onError: ({ error }) => {
              streamError = error;
            },
          })
        : streamText({
            model,
            system: systemPrompt,
            messages: modelMessages,
            temperature: 0.7,
            maxOutputTokens: 4096,
            abortSignal,
            onError: ({ error }) => {
              streamError = error;
            },
          });

      for await (const part of result.fullStream) {
        if (abortSignal?.aborted) {
          return { content, reasoning, aborted: true, toolTraces: traces, streamError };
        }
        if (part.type === 'text-delta' && part.text) {
          content += part.text;
          onTextDelta?.(part.text, content);
        } else if (part.type === 'reasoning-delta' && part.text) {
          reasoning += part.text;
          onReasoningDelta?.(part.text, reasoning);
        } else if (part.type === 'tool-call') {
          upsertTrace({
            toolCallId: part.toolCallId,
            toolName: part.toolName,
            label: describeToolCall(part.toolName, part.input),
            status: 'running',
          });
        } else if (part.type === 'tool-result') {
          const existing = traces.find((t) => t.toolCallId === part.toolCallId);
          upsertTrace({
            toolCallId: part.toolCallId,
            toolName: part.toolName,
            label: existing?.label ?? describeToolCall(part.toolName, part.input),
            status: 'done',
            resultSummary: summarizeToolResult(part.toolName, part.output),
          });
        } else if (part.type === 'tool-error') {
          const existing = traces.find((t) => t.toolCallId === part.toolCallId);
          upsertTrace({
            toolCallId: part.toolCallId,
            toolName: part.toolName,
            label: existing?.label ?? describeToolCall(part.toolName, part.input),
            status: 'error',
            resultSummary: '检索异常',
          });
        } else if (part.type === 'error') {
          streamError = part.error;
        }
      }
    } catch (err) {
      if (abortSignal?.aborted || isAbortError(err)) {
        return { content, reasoning, aborted: true, toolTraces: traces, streamError: null };
      }
      streamError = err;
    }

    return {
      content,
      reasoning,
      aborted: Boolean(abortSignal?.aborted),
      toolTraces: traces,
      streamError,
    };
  };

  let activePrepared = prepared;
  let outcome = await runStream(activePrepared.systemPrompt, toolsRequested);

  // 若远端模型/中转接口明确拒绝 tools 参数且尚未产出正文与工具结果，自动降级至混合预检索模式重试
  if (
    toolsRequested &&
    !outcome.aborted &&
    !outcome.content.trim() &&
    outcome.toolTraces.length === 0 &&
    isToolUnsupportedError(outcome.streamError)
  ) {
    const fallbackPrepared = await api.ai.prepareChatContext(messages, promptId ?? null, {
      enabled: baseContextEnabled,
      bankId: contextOptions?.bankId ?? null,
      includeMatchedQuestions: true,
      toolsEnabled: false,
    });
    if (fallbackPrepared?.systemPrompt) {
      activePrepared = fallbackPrepared;
    }
    outcome = await runStream(activePrepared.systemPrompt, false);
  }

  if (outcome.aborted) {
    return {
      content: outcome.content,
      reasoning: outcome.reasoning,
      aborted: true,
      contextSummary: activePrepared.contextSummary,
      toolTraces: outcome.toolTraces,
    };
  }

  if (outcome.streamError && !outcome.content.trim()) {
    throw enrichStreamError(outcome.streamError, hasImages);
  }

  let finalContent = outcome.content;
  if (!finalContent.trim()) {
    finalContent = '抱歉，模型本次未返回有效文本内容，请稍后重试。';
    onTextDelta?.(finalContent, finalContent);
  }

  return {
    content: finalContent,
    reasoning: outcome.reasoning,
    aborted: false,
    contextSummary: activePrepared.contextSummary,
    toolTraces: outcome.toolTraces,
  };
}
