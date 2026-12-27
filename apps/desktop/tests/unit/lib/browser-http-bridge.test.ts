import { describe, expect, it, vi } from 'vitest';
import {
  createBrowserHttpBridge,
  DEV_BRIDGE_HEADER,
  probeDevHttpBridge,
} from '../../../src/lib/browserHttpBridge';

describe('browserHttpBridge', () => {
  it('AI 流缺少结束帧或包含损坏帧时明确失败，避免返回被截断的内容', async () => {
    for (const body of [
      'data: {"type":"response","status":200,"headers":{}}\n\n',
      'data: invalid\n\ndata: {"type":"end"}\n\n',
    ]) {
      const bridge = createBrowserHttpBridge({ fetchImpl: async () => new Response(body) });
      await expect(
        bridge.invoke('ai_proxy_stream', { onEvent: { onmessage: vi.fn() } }),
      ).rejects.toThrow(/AI 流/);
      bridge.dispose();
    }
  });

  it('拒绝无效的变更游标，避免发起无法恢复的订阅', async () => {
    const close = vi.fn();
    const createEventSource = vi.fn(() => ({ addEventListener: vi.fn(), close }));
    const bridge = createBrowserHttpBridge({ createEventSource });
    for (const sinceSeq of [-1, '1', Number.MAX_SAFE_INTEGER + 1]) {
      await expect(
        bridge.invoke('db_subscribe_changes', { sinceSeq, onChange: {} }),
      ).rejects.toThrow(/游标/);
    }
    expect(createEventSource).toHaveBeenCalledOnce();
    bridge.dispose();
  });

  it('按起始游标订阅独立的数据库变更通道，取消回调时释放连接', async () => {
    const sources = new Map<string, { send: (payload: unknown) => void; close: () => void }>();
    const fetchImpl = vi.fn<typeof fetch>(async () => new Response('null'));
    const bridge = createBrowserHttpBridge({
      baseUrl: '/bridge',
      fetchImpl,
      createEventSource: (url) => {
        const close = vi.fn();
        return {
          addEventListener: (_event, listener) => {
            sources.set(url, {
              send: (payload) => listener({ data: JSON.stringify(payload) }),
              close,
            });
          },
          close,
        };
      },
    });
    const onmessage = vi.fn();
    const id = bridge.transformCallback(onmessage);
    await bridge.invoke('db_subscribe_changes', { sinceSeq: 0, onChange: { id, onmessage } });
    expect(fetchImpl).not.toHaveBeenCalled();
    const source = sources.get('/bridge/events?sinceSeq=0');
    expect(source).toBeDefined();
    const batch = { latestSeq: 3, events: [], fullRefresh: true };
    source!.send(batch);
    expect(onmessage).toHaveBeenCalledWith(batch);
    bridge.unregisterCallback(id);
    expect(source!.close).toHaveBeenCalledOnce();
    source!.send(batch);
    expect(onmessage).toHaveBeenCalledOnce();
    bridge.dispose();
    expect(sources.get('/bridge/events')!.close).toHaveBeenCalledOnce();
  });

  it('probeDevHttpBridge 在桥接在线时返回健康信息，离线时返回 null', async () => {
    const okFetch = vi.fn(
      async () =>
        new Response(
          JSON.stringify({
            ok: true,
            mode: 'dev-bridge',
            version: '2.0.0-beta.3',
            dbPath: 'D:\\test\\questpilot.db',
            features: { localBert: false, embeddedTypst: false },
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        ),
    ) as unknown as typeof fetch;

    const health = await probeDevHttpBridge('/__qp_dev_bridge', 500, okFetch);
    expect(health?.ok).toBe(true);
    expect(health?.dbPath).toBe('D:\\test\\questpilot.db');

    const failFetch = vi.fn(async () => {
      throw new Error('ECONNREFUSED');
    }) as unknown as typeof fetch;
    expect(await probeDevHttpBridge('/__qp_dev_bridge', 100, failFetch)).toBeNull();
  });

  it('invoke 自动附加安全校验头、转发命令、解析 SSE 流与广播 db-changed-event', async () => {
    const sseListeners = new Map<string, (event: { data: string }) => void>();
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const headers = init?.headers as Record<string, string>;
      expect(headers[DEV_BRIDGE_HEADER]).toBe('1');

      if (url.endsWith('/invoke')) {
        const body = JSON.parse(String(init?.body)) as { cmd: string };
        if (body.cmd === 'question_bank_get_all') {
          return new Response(JSON.stringify([{ id: 1, name: '真实SQLite题库' }]), {
            status: 200,
            headers: { 'Content-Type': 'application/json' },
          });
        }
        return new Response(
          JSON.stringify({ code: 'BANK_NOT_FOUND', kind: 'NotFound', message: '题库不存在' }),
          { status: 404, headers: { 'Content-Type': 'application/json' } },
        );
      }

      if (url.endsWith('/stream/ai-proxy')) {
        const encoder = new TextEncoder();
        const stream = new ReadableStream({
          start(controller) {
            controller.enqueue(
              encoder.encode(
                'event: ai-proxy\ndata: {"type":"response","status":200,"headers":{}}\n\n',
              ),
            );
            controller.enqueue(
              encoder.encode('event: ai-proxy\ndata: {"type":"chunk","data":"SGVsbG8="}\n\n'),
            );
            controller.enqueue(encoder.encode('event: ai-proxy\ndata: {"type":"end"}\n\n'));
            controller.close();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'Content-Type': 'text/event-stream' },
        });
      }

      return new Response('not found', { status: 404 });
    }) as unknown as typeof fetch;

    const bridge = createBrowserHttpBridge({
      baseUrl: '/__qp_dev_bridge',
      fetchImpl: fetchMock,
      createEventSource: () => ({
        addEventListener: (type, listener) => {
          sseListeners.set(type, listener);
        },
        close: vi.fn(),
      }),
    });

    // 1. 普通 IPC 调用
    const banks = (await bridge.invoke('question_bank_get_all')) as Array<{ name: string }>;
    expect(banks[0].name).toBe('真实SQLite题库');

    // 2. 错误响应还原 AppError 结构
    await expect(bridge.invoke('question_bank_get_by_id', { id: 999 })).rejects.toMatchObject({
      code: 'BANK_NOT_FOUND',
      message: '题库不存在',
    });

    // 3. SSE db-changed 广播到 Tauri 事件监听器
    const receivedDbEvents: unknown[] = [];
    const cbId = bridge.transformCallback((evt) => receivedDbEvents.push(evt));
    await bridge.invoke('plugin:event|listen', { event: 'db-changed-event', handler: cbId });
    sseListeners.get('db-changed')?.({
      data: JSON.stringify({ latestSeq: 12, events: [{ tableName: 'banks' }] }),
    });
    expect(receivedDbEvents).toHaveLength(1);

    // 4. 流式 AI 代理分片送达 Channel.onmessage
    const chunks: unknown[] = [];
    await bridge.invoke('ai_proxy_stream', {
      request: { requestId: 'r1', method: 'POST', url: 'https://example.com', headers: {} },
      onEvent: { onmessage: (msg: unknown) => chunks.push(msg) },
    });
    expect(chunks).toEqual([
      { type: 'response', status: 200, headers: {} },
      { type: 'chunk', data: 'SGVsbG8=' },
      { type: 'end' },
    ]);

    bridge.dispose();
  });
});
