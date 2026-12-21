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

const MAX_CHAT_FILE_CHARS = 120_000;
const MAX_TOOL_STEPS = 12;
const MAX_OUTPUT_TOKENS = 8192;
const MAX_SYNTHESIS_CONTEXT_CHARS = 180_000;
const FINAL_SYNTHESIS_INSTRUCTION =
  '【最终整理指令】本轮本地题库查询步数已达上限，当前已关闭工具调用。请立即基于对话中已查得的全部题库数据直接整理并输出完整、清晰的最终回答（切勿再输出「继续往下翻」等过程性过渡语；若大题库尚未全量读完，请如实注明当前覆盖的题数与范围）。';
const LENGTH_TRUNCATION_NOTICE =
  '\n\n---\n> 提示：本次回答已达到单次最大输出长度上限，可回复「继续」让 AI 接着补充剩余内容。';

interface CollectedToolOutput {
  label: string;
  toolName: string;
  output: unknown;
}

export type { AiChatToolTrace };

export interface StreamAiChatOptions {
  messages: AiMessage[];
  promptId?: number | null;
  contextOptions?: AiChatContextOptions | null;
  enableTools?: boolean;
  /** 最大工具编排步数（默认 12 步，最后 1 步固定保留为无工具最终整理步）。 */
  maxToolSteps?: number;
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

function buildFallbackSynthesisMessage(outputs: CollectedToolOutput[]): string {
  const perItemBudget = Math.max(
    1_500,
    Math.floor(MAX_SYNTHESIS_CONTEXT_CHARS / Math.max(outputs.length, 1)),
  );
  const blocks: string[] = [];
  let usedChars = 0;

  for (let i = 0; i < outputs.length; i += 1) {
    const item = outputs[i];
    let serialized = '';
    try {
      serialized = JSON.stringify(item.output);
    } catch {
      serialized = String(item.output);
    }
    const remaining = MAX_SYNTHESIS_CONTEXT_CHARS - usedChars;
    if (remaining <= 200) {
      blocks.push(`（其余 ${outputs.length - i} 次查询结果因长度预算已省略）`);
      break;
    }
    const limit = Math.min(perItemBudget, remaining);
    const snippet =
      serialized.length > limit ? `${serialized.slice(0, limit)}…（已截断）` : serialized;
    blocks.push(`### 查询 ${i + 1}：${item.label}（${item.toolName}）\n${snippet}`);
    usedChars += snippet.length;
  }

  return [
    '以下是你在本轮中已通过本地题库工具实际查询到的真实数据，目前工具查询阶段已结束，请不要再调用工具。',
    '请直接基于这些真实数据，为用户整理并输出完整、清晰、结构化的最终回答（若大题库仅获取了部分页，请如实注明已覆盖范围与题数，严禁编造未查到的题号或内容）：',
    '',
    ...blocks,
  ].join('\n');
}

/**
 * 通过 Rust 密钥安全流式代理 + Vercel AI SDK `streamText` 执行流式 AI 对话。
 * 默认挂载 5 个本地只读题库工具（按 >= 256K 模型上下文基线配置预算，默认最多 12 步，最后 1 步自动锁定为无工具最终整理步，并具备兜底合成通道）；
 * 若遇不支持 Tool Calling 的旧接口或中转站，自动降级为混合预检索纯文本流式模式。
 */
export async function streamAiChat(options: StreamAiChatOptions): Promise<StreamAiChatResult> {
  const {
    messages,
    promptId,
    contextOptions,
    enableTools = true,
    maxToolSteps = MAX_TOOL_STEPS,
    abortSignal,
    transport,
    onTextDelta,
    onReasoningDelta,
    onToolTracesChange,
  } = options;

  const effectiveMaxToolSteps = Math.max(2, Math.floor(maxToolSteps));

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
      contextSummary: legacy.contextSummary ?? undefined,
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
      { timeoutSecs: hasImages ? 240 : 180, transport },
    ),
  ]);

  const modelMessages = toAiSdkModelMessages(messages);

  const runStream = async (
    systemPrompt: string,
    withTools: boolean,
    overrideMessages?: ModelMessage[],
    initialState?: {
      content: string;
      reasoning: string;
      traces: AiChatToolTrace[];
    },
  ): Promise<{
    content: string;
    reasoning: string;
    aborted: boolean;
    toolTraces: AiChatToolTrace[];
    collectedToolOutputs: CollectedToolOutput[];
    lastStepFinishReason: string | null;
    lastStepHadText: boolean;
    streamError: unknown;
  }> => {
    let content = initialState?.content ?? '';
    let reasoning = initialState?.reasoning ?? '';
    let streamError: unknown = null;
    let currentStepText = '';
    let lastStepFinishReason: string | null = null;
    let lastStepHadText = false;
    let needParagraphBreak = content.trim().length > 0;
    const traces: AiChatToolTrace[] = initialState ? [...initialState.traces] : [];
    const collectedToolOutputs: CollectedToolOutput[] = [];

    const emitText = (chunk: string) => {
      if (!chunk) return;
      if (needParagraphBreak) {
        if (content.length > 0 && !content.endsWith('\n') && !chunk.startsWith('\n')) {
          content += '\n\n';
          onTextDelta?.('\n\n', content);
        }
        needParagraphBreak = false;
      }
      content += chunk;
      currentStepText += chunk;
      onTextDelta?.(chunk, content);
    };

    const upsertTrace = (next: AiChatToolTrace) => {
      const idx = traces.findIndex((t) => t.toolCallId === next.toolCallId);
      if (idx >= 0) {
        traces[idx] = next;
      } else {
        traces.push(next);
      }
      onToolTracesChange?.([...traces]);
    };

    const targetMessages = overrideMessages ?? modelMessages;

    try {
      const result = withTools
        ? streamText({
            model,
            system: systemPrompt,
            messages: targetMessages,
            tools: createAiStudyTools(),
            stopWhen: stepCountIs(effectiveMaxToolSteps),
            prepareStep: ({ stepNumber }) => {
              if (stepNumber >= effectiveMaxToolSteps - 1) {
                return {
                  toolChoice: 'none',
                  instructions: `${systemPrompt}\n\n${FINAL_SYNTHESIS_INSTRUCTION}`,
                };
              }
              return undefined;
            },
            temperature: 0.7,
            maxOutputTokens: MAX_OUTPUT_TOKENS,
            abortSignal,
            onError: ({ error }) => {
              streamError = error;
            },
          })
        : streamText({
            model,
            system: systemPrompt,
            messages: targetMessages,
            temperature: 0.7,
            maxOutputTokens: MAX_OUTPUT_TOKENS,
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
            toolTraces: traces,
            collectedToolOutputs,
            lastStepFinishReason,
            lastStepHadText,
            streamError,
          };
        }
        if (part.type === 'start-step') {
          if (content.trim().length > 0) {
            needParagraphBreak = true;
          }
          currentStepText = '';
        } else if (part.type === 'text-delta' && part.text) {
          emitText(part.text);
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
          const label = existing?.label ?? describeToolCall(part.toolName, part.input);
          upsertTrace({
            toolCallId: part.toolCallId,
            toolName: part.toolName,
            label,
            status: 'done',
            resultSummary: summarizeToolResult(part.toolName, part.output),
          });
          collectedToolOutputs.push({
            label,
            toolName: part.toolName,
            output: part.output,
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
        } else if (part.type === 'finish-step') {
          lastStepFinishReason = part.finishReason;
          lastStepHadText = currentStepText.trim().length > 0;
        } else if (part.type === 'finish') {
          if (!lastStepFinishReason) {
            lastStepFinishReason = part.finishReason;
          }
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
          toolTraces: traces,
          collectedToolOutputs,
          lastStepFinishReason,
          lastStepHadText,
          streamError: null,
        };
      }
      streamError = err;
    }

    return {
      content,
      reasoning,
      aborted: Boolean(abortSignal?.aborted),
      toolTraces: traces,
      collectedToolOutputs,
      lastStepFinishReason,
      lastStepHadText,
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

  // 兜底合成通道：若工具循环因中转站忽略/拒绝 `tool_choice: 'none'`、达到步数上限仍停在 `tool-calls`
  // 或最后一步未产出正文，自动将已取回的本地题库数据转为无工具最终整理请求，避免半途截断或空回复
  if (
    toolsRequested &&
    !outcome.aborted &&
    outcome.collectedToolOutputs.length > 0 &&
    (outcome.lastStepFinishReason === 'tool-calls' ||
      !outcome.lastStepHadText ||
      !outcome.content.trim())
  ) {
    const synthesisMessages: ModelMessage[] = [
      ...modelMessages,
      {
        role: 'user',
        content: buildFallbackSynthesisMessage(outcome.collectedToolOutputs),
      },
    ];
    const synthesisOutcome = await runStream(
      activePrepared.systemPrompt,
      false,
      synthesisMessages,
      {
        content: outcome.content,
        reasoning: outcome.reasoning,
        traces: outcome.toolTraces,
      },
    );
    if (synthesisOutcome.aborted || synthesisOutcome.lastStepHadText) {
      outcome = {
        ...synthesisOutcome,
        collectedToolOutputs: outcome.collectedToolOutputs,
      };
    } else if (synthesisOutcome.streamError && !outcome.streamError) {
      outcome = {
        ...outcome,
        streamError: synthesisOutcome.streamError,
      };
    }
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
  } else if (outcome.lastStepFinishReason === 'length') {
    finalContent += LENGTH_TRUNCATION_NOTICE;
    onTextDelta?.(LENGTH_TRUNCATION_NOTICE, finalContent);
  }

  return {
    content: finalContent,
    reasoning: outcome.reasoning,
    aborted: false,
    contextSummary: activePrepared.contextSummary,
    toolTraces: outcome.toolTraces,
  };
}
