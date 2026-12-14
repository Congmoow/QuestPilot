import { describe, expect, it, vi } from 'vitest';
import type { AiProxyStreamEvent, AiProxyStreamRequest } from '../../../src/api';
import {
  normalizeAnthropicBaseUrl,
  normalizeGeminiBaseUrl,
  normalizeOpenAiBaseUrl,
} from '../../../src/features/ai-sdk/providerFactory';
import {
  createTauriProxyFetch,
  type ProxyFetchTransport,
} from '../../../src/features/ai-sdk/proxyFetch';
import {
  normalizeStreamedQuestion,
  splitTextIntoParseChunks,
  streamParseQuestions,
} from '../../../src/features/ai-sdk/importStream';
import { streamAiChat } from '../../../src/features/ai-sdk/chatStream';
import api from '../../../src/api';

function toBase64(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return globalThis.btoa(binary);
}

function textToBase64(text: string): string {
  return toBase64(new TextEncoder().encode(text));
}

function sseDataLine(payload: unknown): string {
  return `data: ${JSON.stringify(payload)}\n\n`;
}

describe('Vercel AI SDK + Rust 密钥安全流式代理', () => {
  it('Provider URL 规范化避免重复 /v1 或 /chat/completions 拼接', () => {
    expect(normalizeOpenAiBaseUrl('https://api.deepseek.com')).toBe('https://api.deepseek.com/v1');
    expect(normalizeOpenAiBaseUrl('https://api.openai.com/v1/')).toBe('https://api.openai.com/v1');
    expect(normalizeOpenAiBaseUrl('https://relay.example.com/v1/chat/completions')).toBe(
      'https://relay.example.com/v1',
    );
    expect(normalizeAnthropicBaseUrl('https://api.anthropic.com')).toBe(
      'https://api.anthropic.com/v1',
    );
    expect(normalizeAnthropicBaseUrl('https://api.anthropic.com/v1/messages')).toBe(
      'https://api.anthropic.com/v1',
    );
    expect(normalizeGeminiBaseUrl('https://generativelanguage.googleapis.com')).toBe(
      'https://generativelanguage.googleapis.com/v1beta',
    );
  });

  it('createTauriProxyFetch 无损重组跨分片的 3 字节中文 UTF-8，且 AbortSignal 触发 Rust 断流', async () => {
    const abortMock = vi.fn(async () => true);
    const splitTransport: ProxyFetchTransport = {
      streamProxy: async (_req, onEvent) => {
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        // 将「题」(E9 A2 98) 拆成两块 Base64 分片
        onEvent({ type: 'chunk', data: toBase64(new Uint8Array([0xe9, 0xa2])) });
        onEvent({ type: 'chunk', data: toBase64(new Uint8Array([0x98, 0x21])) });
        onEvent({ type: 'end' });
      },
      abortProxyStream: abortMock,
    };

    const proxyFetch = createTauriProxyFetch({ transport: splitTransport });
    const resp = await proxyFetch('https://api.deepseek.com/v1/chat/completions', {
      method: 'POST',
      body: JSON.stringify({ stream: true }),
    });
    expect(resp.status).toBe(200);
    await expect(resp.text()).resolves.toBe('题!');

    // 验证中途 Abort 立即调用 abortProxyStream
    let capturedRequestId = '';
    const hangingTransport: ProxyFetchTransport = {
      streamProxy: async (req) => {
        capturedRequestId = req.requestId;
        await new Promise(() => {
          // 模拟挂起的远端连接
        });
      },
      abortProxyStream: abortMock,
    };

    const controller = new AbortController();
    const abortFetch = createTauriProxyFetch({ transport: hangingTransport });
    const pending = abortFetch('https://api.deepseek.com/v1/chat/completions', {
      method: 'POST',
      signal: controller.signal,
    });
    controller.abort();
    await expect(pending).rejects.toThrow(/已取消/);
    expect(abortMock).toHaveBeenCalledWith(capturedRequestId);
  });

  it('streamAiChat 通过 streamText 实时输出正文与思考过程，并透传占位认证头由 Rust 注入真实密钥', async () => {
    const prepareSpy = vi.spyOn(api.ai, 'prepareChatContext').mockResolvedValueOnce({
      provider: 'openai',
      apiUrl: 'https://api.deepseek.com',
      modelId: 'deepseek-reasoner',
      systemPrompt: '你是学习助手',
      contextSummary: {
        enabled: true,
        bankCount: 1,
        totalQuestions: 10,
        wrongCount: 2,
        dueReviewCount: 1,
        matchedQuestionCount: 1,
        focusedBankName: null,
      },
    });

    const capturedReqs: AiProxyStreamRequest[] = [];
    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (req, onEvent) => {
        capturedReqs.push(req);
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        const chunks = [
          sseDataLine({
            id: 'chatcmpl-1',
            object: 'chat.completion.chunk',
            choices: [
              { index: 0, delta: { role: 'assistant', reasoning_content: '先分析死锁条件' } },
            ],
          }),
          sseDataLine({
            id: 'chatcmpl-1',
            object: 'chat.completion.chunk',
            choices: [{ index: 0, delta: { content: '死锁包含' } }],
          }),
          sseDataLine({
            id: 'chatcmpl-1',
            object: 'chat.completion.chunk',
            choices: [{ index: 0, delta: { content: '四个必要条件。' }, finish_reason: 'stop' }],
          }),
          'data: [DONE]\n\n',
        ];
        for (const chunk of chunks) {
          onEvent({ type: 'chunk', data: textToBase64(chunk) });
        }
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    const textDeltas: string[] = [];
    const reasoningDeltas: string[] = [];
    const result = await streamAiChat({
      messages: [{ role: 'user', content: '解释死锁条件' }],
      transport: mockTransport,
      onTextDelta: (delta) => textDeltas.push(delta),
      onReasoningDelta: (delta) => reasoningDeltas.push(delta),
    });

    prepareSpy.mockRestore();

    expect(result.aborted).toBe(false);
    expect(result.content).toBe('死锁包含四个必要条件。');
    expect(result.reasoning).toContain('先分析死锁条件');
    expect(textDeltas).toEqual(['死锁包含', '四个必要条件。']);
    expect(reasoningDeltas).toEqual(['先分析死锁条件']);
    expect(capturedReqs[0]?.url).toBe('https://api.deepseek.com/v1/chat/completions');
    // 前端仅传递占位符，绝不携带真实密钥
    expect(JSON.stringify(capturedReqs[0]?.headers)).toContain('qp-proxy-managed');
  });

  it('streamParseQuestions 通过 streamText + Output.array + elementStream 逐题实时产出已校验题目', async () => {
    const targetSpy = vi.spyOn(api.ai, 'getRuntimeTarget').mockResolvedValueOnce({
      provider: 'openai',
      apiUrl: 'https://api.openai.com/v1',
      modelId: 'gpt-4o-mini',
    });

    const jsonPart1 =
      '{"elements":[{"type":"single","content":"HTTP 默认端口是？","options":[{"id":"a","text":"80"},{"id":"b","text":"443"}],"answer":"a","analysis":"HTTP 默认 80"},';
    const jsonPart2 =
      '{"type":"boolean","content":"TCP 是面向连接的可靠协议。","answer":"true","analysis":"三次握手建立连接"}]}';

    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (_req, onEvent: (e: AiProxyStreamEvent) => void) => {
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        const emitChunk = (content: string, finish?: string) => {
          onEvent({
            type: 'chunk',
            data: textToBase64(
              sseDataLine({
                id: 'chatcmpl-import-1',
                object: 'chat.completion.chunk',
                choices: [{ index: 0, delta: { content }, finish_reason: finish ?? null }],
              }),
            ),
          });
        };
        emitChunk(jsonPart1);
        await new Promise((resolve) => setTimeout(resolve, 15));
        emitChunk(jsonPart2, 'stop');
        onEvent({ type: 'chunk', data: textToBase64('data: [DONE]\n\n') });
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    const arrivalContents: string[] = [];
    const res = await streamParseQuestions({
      content: '1. HTTP 默认端口？\n2. TCP 是面向连接的可靠协议。',
      transport: mockTransport,
      onQuestion: (q) => arrivalContents.push(q.content),
    });

    targetSpy.mockRestore();

    expect(res.aborted).toBe(false);
    expect(res.chunkErrors).toEqual([]);
    expect(res.questions).toHaveLength(2);
    expect(arrivalContents).toEqual(['HTTP 默认端口是？', 'TCP 是面向连接的可靠协议。']);
    expect(res.questions[0].answer).toBe('A');
    expect(res.questions[0].options?.[0].id).toBe('A');
    expect(res.questions[1].answer).toBe('正确');
  });

  it('normalizeStreamedQuestion 与 splitTextIntoParseChunks 正确规范化题型与分块边界', () => {
    const normalized = normalizeStreamedQuestion({
      type: 'fill',
      content: 'TCP 中文全称是 ___ ，默认 HTTP 端口为 ___ 。',
      answer: '传输控制协议，80',
    });
    expect(normalized?.type).toBe('fill');
    expect(normalized?.answer).toBe('传输控制协议|80');

    const longText = Array.from(
      { length: 8 },
      (_, i) => `${i + 1}. ${'题目内容示例'.repeat(25)}\n答案：A`,
    ).join('\n');
    const chunks = splitTextIntoParseChunks(longText, 300);
    expect(chunks.length).toBeGreaterThan(1);
    expect(chunks.join('\n')).toContain('8.');
  });

  it('streamAiChat 支持多步 Tool Calling：按需检索本地题库并将结果回传模型生成最终回答', async () => {
    const prepareSpy = vi.spyOn(api.ai, 'prepareChatContext').mockResolvedValueOnce({
      provider: 'openai',
      apiUrl: 'https://api.deepseek.com',
      modelId: 'deepseek-chat',
      systemPrompt: '你是 QuestPilot 学习助手',
      contextSummary: {
        enabled: true,
        bankCount: 1,
        totalQuestions: 272,
        wrongCount: 0,
        dueReviewCount: 0,
        matchedQuestionCount: 0,
        focusedBankName: null,
      },
    });
    const searchToolSpy = vi.spyOn(api.aiTools, 'searchQuestions').mockResolvedValueOnce({
      query: '双边滤波',
      engine: 'qp-local-ngram-v2',
      totalReturned: 1,
      items: [
        {
          id: 505,
          bankId: 14,
          bankName: '计算机视觉',
          type: 'single',
          content: '下列哪种滤波器在去噪的同时能较好地保持边缘信息？',
          options: ['A. 均值滤波', 'B. 高斯滤波', 'C. 双边滤波', 'D. 方框滤波'],
          answer: 'C',
          analysis: null,
          hasAnalysis: false,
          similarity: 0.88,
        },
      ],
    });

    let stepIdx = 0;
    const capturedBodies: string[] = [];
    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (req, onEvent) => {
        stepIdx += 1;
        capturedBodies.push(req.body ?? '');
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        if (stepIdx === 1) {
          const chunks = [
            sseDataLine({
              id: 'call-step-1',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    tool_calls: [
                      {
                        index: 0,
                        id: 'call_bilateral_1',
                        type: 'function',
                        function: {
                          name: 'search_questions',
                          arguments: '{"query":"双边滤波"}',
                        },
                      },
                    ],
                  },
                },
              ],
            }),
            sseDataLine({
              id: 'call-step-1',
              object: 'chat.completion.chunk',
              choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }],
            }),
            'data: [DONE]\n\n',
          ];
          for (const chunk of chunks) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        } else {
          const chunks = [
            sseDataLine({
              id: 'call-step-2',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    content: '本地题库 [题目#505] 考查了双边滤波（答案 C）。',
                  },
                  finish_reason: 'stop',
                },
              ],
            }),
            'data: [DONE]\n\n',
          ];
          for (const chunk of chunks) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        }
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    const traceSnapshots: string[] = [];
    try {
      const result = await streamAiChat({
        messages: [{ role: 'user', content: '题库里有没有关于双边滤波的题？' }],
        transport: mockTransport,
        onToolTracesChange: (traces) => {
          traceSnapshots.push(traces.map((t) => `${t.toolName}:${t.status}`).join(','));
        },
      });

      expect(stepIdx).toBe(2);
      expect(searchToolSpy).toHaveBeenCalledWith('双边滤波', null, 20);
      expect(capturedBodies[0]).toContain('search_questions');
      expect(capturedBodies[1]).toContain('505');
      expect(result.content).toContain('[题目#505]');
      expect(result.toolTraces).toHaveLength(1);
      expect(result.toolTraces[0]).toMatchObject({
        toolName: 'search_questions',
        status: 'done',
        resultSummary: '命中 1 题',
      });
      expect(traceSnapshots).toContain('search_questions:running');
      expect(traceSnapshots).toContain('search_questions:done');
    } finally {
      prepareSpy.mockRestore();
      searchToolSpy.mockRestore();
    }
  });

  it('streamAiChat 遇不支持 tools 参数的旧模型时自动降级为混合预检索纯文本流式对话', async () => {
    const prepareSpy = vi
      .spyOn(api.ai, 'prepareChatContext')
      .mockResolvedValueOnce({
        provider: 'openai',
        apiUrl: 'https://legacy-relay.example.com',
        modelId: 'legacy-model',
        systemPrompt: '工具模式系统提示',
        contextSummary: {
          enabled: true,
          bankCount: 1,
          totalQuestions: 10,
          wrongCount: 0,
          dueReviewCount: 0,
          matchedQuestionCount: 0,
          focusedBankName: null,
        },
      })
      .mockResolvedValueOnce({
        provider: 'openai',
        apiUrl: 'https://legacy-relay.example.com',
        modelId: 'legacy-model',
        systemPrompt: '降级混合检索系统提示（含 #505）',
        contextSummary: {
          enabled: true,
          bankCount: 1,
          totalQuestions: 10,
          wrongCount: 0,
          dueReviewCount: 0,
          matchedQuestionCount: 1,
          focusedBankName: null,
        },
      });

    let callCount = 0;
    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (_req, onEvent) => {
        callCount += 1;
        if (callCount === 1) {
          onEvent({
            type: 'response',
            status: 400,
            headers: { 'content-type': 'application/json' },
          });
          onEvent({
            type: 'chunk',
            data: textToBase64(
              JSON.stringify({
                error: { message: 'This model does not support tools parameter.' },
              }),
            ),
          });
          onEvent({ type: 'end' });
          return;
        }
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        onEvent({
          type: 'chunk',
          data: textToBase64(
            sseDataLine({
              id: 'fallback-1',
              object: 'chat.completion.chunk',
              choices: [
                { index: 0, delta: { content: '已自动降级完成回答。' }, finish_reason: 'stop' },
              ],
            }),
          ),
        });
        onEvent({ type: 'chunk', data: textToBase64('data: [DONE]\n\n') });
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    const result = await streamAiChat({
      messages: [{ role: 'user', content: '查双边滤波' }],
      transport: mockTransport,
    });

    expect(callCount).toBe(2);
    expect(prepareSpy).toHaveBeenNthCalledWith(
      1,
      expect.any(Array),
      null,
      expect.objectContaining({ toolsEnabled: true, includeMatchedQuestions: false }),
    );
    expect(prepareSpy).toHaveBeenNthCalledWith(
      2,
      expect.any(Array),
      null,
      expect.objectContaining({ toolsEnabled: false, includeMatchedQuestions: true }),
    );
    expect(result.content).toBe('已自动降级完成回答。');
    expect(result.toolTraces).toEqual([]);
    prepareSpy.mockRestore();
  });

  it('streamAiChat 达到工具步数上限时自动在最后一步锁定 tool_choice=none 并分段输出完整总结', async () => {
    const prepareSpy = vi.spyOn(api.ai, 'prepareChatContext').mockResolvedValueOnce({
      provider: 'openai',
      apiUrl: 'https://api.deepseek.com',
      modelId: 'deepseek-chat',
      systemPrompt: '你是 QuestPilot 学习助手',
      contextSummary: {
        enabled: true,
        bankCount: 1,
        totalQuestions: 272,
        wrongCount: 0,
        dueReviewCount: 0,
        matchedQuestionCount: 0,
        focusedBankName: null,
      },
    });
    const outlineSpy = vi
      .spyOn(api.aiTools, 'getBankOutline')
      .mockResolvedValueOnce({
        bankId: 14,
        bankName: '计算机视觉',
        page: 1,
        pageSize: 100,
        total: 272,
        totalPages: 3,
        hasMore: true,
        items: [
          { id: 505, type: 'single', stem: '双边滤波为什么能够保边去噪？', hasAnalysis: false },
          { id: 543, type: 'single', stem: '相机标定的主要求解目标是什么？', hasAnalysis: false },
        ],
      })
      .mockResolvedValueOnce({
        bankId: 14,
        bankName: '计算机视觉',
        page: 2,
        pageSize: 100,
        total: 272,
        totalPages: 3,
        hasMore: true,
        items: [
          { id: 557, type: 'single', stem: '结构光三维测量常用光源类型？', hasAnalysis: false },
          {
            id: 559,
            type: 'single',
            stem: 'StereoBM 的 numDisparities 要求？',
            hasAnalysis: false,
          },
        ],
      });

    let stepIdx = 0;
    const capturedBodies: string[] = [];
    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (req, onEvent) => {
        stepIdx += 1;
        capturedBodies.push(req.body ?? '');
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        if (stepIdx === 1) {
          for (const chunk of [
            sseDataLine({
              id: 'outline-step-1',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    content: '我来总览「计算机视觉」题库大纲。',
                    tool_calls: [
                      {
                        index: 0,
                        id: 'call_outline_1',
                        type: 'function',
                        function: {
                          name: 'get_bank_outline',
                          arguments: '{"bankId":14,"page":1,"pageSize":100}',
                        },
                      },
                    ],
                  },
                },
              ],
            }),
            sseDataLine({
              id: 'outline-step-1',
              object: 'chat.completion.chunk',
              choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }],
            }),
            'data: [DONE]\n\n',
          ]) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        } else if (stepIdx === 2) {
          for (const chunk of [
            sseDataLine({
              id: 'outline-step-2',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    content: '继续拉取第 2 页。',
                    tool_calls: [
                      {
                        index: 0,
                        id: 'call_outline_2',
                        type: 'function',
                        function: {
                          name: 'get_bank_outline',
                          arguments: '{"bankId":14,"page":2,"pageSize":100}',
                        },
                      },
                    ],
                  },
                },
              ],
            }),
            sseDataLine({
              id: 'outline-step-2',
              object: 'chat.completion.chunk',
              choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }],
            }),
            'data: [DONE]\n\n',
          ]) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        } else {
          for (const chunk of [
            sseDataLine({
              id: 'outline-step-3',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    content:
                      '### 计算机视觉知识点划分\n1. 图像滤波（#505）\n2. 立体视觉与标定（#543、#557、#559）',
                  },
                  finish_reason: 'stop',
                },
              ],
            }),
            'data: [DONE]\n\n',
          ]) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        }
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    try {
      const result = await streamAiChat({
        messages: [{ role: 'user', content: '计算机视觉的题目按知识点划分' }],
        maxToolSteps: 3,
        transport: mockTransport,
      });

      expect(stepIdx).toBe(3);
      expect(outlineSpy).toHaveBeenCalledTimes(2);
      const finalStepReq = JSON.parse(capturedBodies[2] ?? '{}') as {
        tool_choice?: string;
        messages?: Array<{ role: string; content: string }>;
      };
      expect(finalStepReq.tool_choice).toBe('none');
      expect(JSON.stringify(finalStepReq.messages)).toContain('最终整理指令');
      expect(result.content).toBe(
        '我来总览「计算机视觉」题库大纲。\n\n继续拉取第 2 页。\n\n### 计算机视觉知识点划分\n1. 图像滤波（#505）\n2. 立体视觉与标定（#543、#557、#559）',
      );
      expect(result.toolTraces).toHaveLength(2);
      expect(result.toolTraces[0]).toMatchObject({
        toolName: 'get_bank_outline',
        label: '总览题库#14题目大纲',
        status: 'done',
        resultSummary: '获取 2 / 共 272 题（第 1/3 页）',
      });
      expect(result.toolTraces[1]).toMatchObject({
        toolName: 'get_bank_outline',
        label: '总览题库#14题目大纲（第 2 页）',
        status: 'done',
        resultSummary: '获取 2 / 共 272 题（第 2/3 页）',
      });
    } finally {
      prepareSpy.mockRestore();
      outlineSpy.mockRestore();
    }
  });

  it('streamAiChat 遇中转站忽略 tool_choice=none 导致末尾无正文时，自动触发无工具兜底合成而非返回空内容错误', async () => {
    const prepareSpy = vi.spyOn(api.ai, 'prepareChatContext').mockResolvedValueOnce({
      provider: 'openai',
      apiUrl: 'https://relay.example.com',
      modelId: 'deepseek-v4-flash',
      systemPrompt: '你是 QuestPilot 学习助手',
      contextSummary: {
        enabled: true,
        bankCount: 1,
        totalQuestions: 272,
        wrongCount: 0,
        dueReviewCount: 0,
        matchedQuestionCount: 0,
        focusedBankName: null,
      },
    });
    const listSpy = vi.spyOn(api.aiTools, 'listBankQuestions').mockResolvedValue({
      page: 1,
      pageSize: 20,
      total: 272,
      hasMore: true,
      items: [
        {
          id: 505,
          bankId: 14,
          bankName: '计算机视觉',
          type: 'single',
          content: '下列哪种滤波器能在去噪的同时较好保边？',
          options: ['A. 均值滤波', 'B. 高斯滤波', 'C. 双边滤波'],
          answer: 'C',
          analysis: null,
          hasAnalysis: false,
        },
      ],
    });

    let reqCount = 0;
    const capturedBodies: string[] = [];
    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (req, onEvent) => {
        reqCount += 1;
        capturedBodies.push(req.body ?? '');
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        if (reqCount <= 2) {
          // 模拟极端情况：即使第 2 步传了 tool_choice='none'，某些中转模型仍继续发出 tool_calls 且无正文
          for (const chunk of [
            sseDataLine({
              id: `stubborn-step-${reqCount}`,
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    tool_calls: [
                      {
                        index: 0,
                        id: `call_list_${reqCount}`,
                        type: 'function',
                        function: {
                          name: 'list_bank_questions',
                          arguments: `{"bankId":14,"page":${reqCount},"pageSize":20}`,
                        },
                      },
                    ],
                  },
                },
              ],
            }),
            sseDataLine({
              id: `stubborn-step-${reqCount}`,
              object: 'chat.completion.chunk',
              choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }],
            }),
            'data: [DONE]\n\n',
          ]) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        } else {
          // 第 3 次请求为无工具兜底合成
          for (const chunk of [
            sseDataLine({
              id: 'fallback-synthesis-1',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: {
                    role: 'assistant',
                    content: '基于已读取的题库数据，图像滤波模块包含 [题目#505] 双边滤波。',
                  },
                  finish_reason: 'stop',
                },
              ],
            }),
            'data: [DONE]\n\n',
          ]) {
            onEvent({ type: 'chunk', data: textToBase64(chunk) });
          }
        }
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    try {
      const result = await streamAiChat({
        messages: [{ role: 'user', content: '计算机视觉按知识点划分' }],
        maxToolSteps: 2,
        transport: mockTransport,
      });

      expect(reqCount).toBe(3);
      const synthesisBody = JSON.parse(capturedBodies[2] ?? '{}') as {
        tools?: unknown;
        messages?: Array<{ role: string; content: string }>;
      };
      expect(synthesisBody.tools).toBeUndefined();
      expect(JSON.stringify(synthesisBody.messages)).toContain('双边滤波');
      expect(result.content).toContain('[题目#505]');
      expect(result.content).not.toContain('未返回有效文本内容');
      expect(result.toolTraces.length).toBeGreaterThanOrEqual(1);
    } finally {
      prepareSpy.mockRestore();
      listSpy.mockRestore();
    }
  });

  it('streamAiChat 命中单次输出长度上限（finish_reason=length）时追加清晰续写提示', async () => {
    const prepareSpy = vi.spyOn(api.ai, 'prepareChatContext').mockResolvedValueOnce({
      provider: 'openai',
      apiUrl: 'https://api.deepseek.com',
      modelId: 'deepseek-chat',
      systemPrompt: '你是学习助手',
      contextSummary: {
        enabled: true,
        bankCount: 1,
        totalQuestions: 10,
        wrongCount: 0,
        dueReviewCount: 0,
        matchedQuestionCount: 0,
        focusedBankName: null,
      },
    });

    const mockTransport: ProxyFetchTransport = {
      streamProxy: async (_req, onEvent) => {
        onEvent({
          type: 'response',
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
        onEvent({
          type: 'chunk',
          data: textToBase64(
            sseDataLine({
              id: 'length-limit-1',
              object: 'chat.completion.chunk',
              choices: [
                {
                  index: 0,
                  delta: { role: 'assistant', content: '模块 1-13 分类汇总如下……' },
                  finish_reason: 'length',
                },
              ],
            }),
          ),
        });
        onEvent({ type: 'chunk', data: textToBase64('data: [DONE]\n\n') });
        onEvent({ type: 'end' });
      },
      abortProxyStream: async () => true,
    };

    try {
      const result = await streamAiChat({
        messages: [{ role: 'user', content: '输出全库详细题解' }],
        transport: mockTransport,
      });
      expect(result.content).toContain('模块 1-13 分类汇总如下……');
      expect(result.content).toContain('回复「继续」');
    } finally {
      prepareSpy.mockRestore();
    }
  });
});
