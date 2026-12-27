import type { AiProxyStreamEvent } from '@questpilot/bindings';
import { z } from 'zod';
import { createBrowserIpc, parseChangeCursor } from './browserIpc';

export const DEV_BRIDGE_BASE_URL = '/__qp_dev_bridge';
export const DEV_BRIDGE_HEADER = 'X-QuestPilot-Dev-Bridge';

export interface DevBridgeHealth {
  ok: true;
  mode: 'dev-bridge';
  version: string;
  dbPath: string;
  features: {
    localBert: boolean;
    embeddedTypst: boolean;
  };
}

interface EventSourceLike {
  addEventListener(type: string, listener: (event: { data: string }) => void): void;
  close(): void;
}

export interface BrowserHttpBridgeOptions {
  baseUrl?: string;
  fetchImpl?: typeof fetch;
  createEventSource?: (url: string) => EventSourceLike;
}

export interface BrowserHttpBridge {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  transformCallback: (callback?: (payload: unknown) => void, once?: boolean) => number;
  unregisterCallback: (id: number) => void;
  unregisterEventListener: (event: string, eventId: number) => void;
  dispose: () => void;
}

/**
 * 快速探测本地 Rust axum 开发态 HTTP 桥是否已启动（默认超时 450ms，不阻塞无 Rust 纯前端预览）。
 */
export async function probeDevHttpBridge(
  baseUrl = DEV_BRIDGE_BASE_URL,
  timeoutMs = 450,
  fetchImpl: typeof fetch = fetch,
): Promise<DevBridgeHealth | null> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const response = await fetchImpl(`${baseUrl}/health`, {
      method: 'GET',
      signal: controller.signal,
      headers: { Accept: 'application/json' },
    });
    if (!response.ok) return null;
    const data = (await response.json()) as Partial<DevBridgeHealth>;
    if (data?.ok === true && data?.mode === 'dev-bridge') {
      return {
        ok: true,
        mode: 'dev-bridge',
        version: data.version ?? '',
        dbPath: data.dbPath ?? '',
        features: {
          localBert: Boolean(data.features?.localBert),
          embeddedTypst: Boolean(data.features?.embeddedTypst),
        },
      };
    }
    return null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

const proxyEvent = z.discriminatedUnion('type', [
  z.object({
    type: z.literal('response'),
    status: z.number().int().min(200).max(599),
    headers: z.record(z.string(), z.string()),
  }),
  z.object({ type: z.literal('chunk'), data: z.string() }),
  z.object({ type: z.literal('error'), message: z.string() }),
  z.object({ type: z.literal('end') }),
]) satisfies z.ZodType<AiProxyStreamEvent>;

async function consumeSseJsonStream(
  response: Response,
  onMessage: (payload: AiProxyStreamEvent) => void,
): Promise<void> {
  if (!response.body) throw new Error('AI 流缺少响应正文');
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  let terminated = false;

  const flushBlocks = (raw: string): string => {
    const normalized = raw.replace(/\r\n/g, '\n');
    const blocks = normalized.split('\n\n');
    const remainder = blocks.pop() ?? '';
    for (const block of blocks) {
      const dataLines: string[] = [];
      for (const line of block.split('\n')) {
        if (line.startsWith('data:')) {
          dataLines.push(line.slice(5).trimStart());
        }
      }
      if (dataLines.length === 0) continue;
      const joined = dataLines.join('\n').trim();
      if (!joined) continue;
      let event: AiProxyStreamEvent;
      try {
        event = proxyEvent.parse(JSON.parse(joined));
      } catch {
        throw new Error('AI 流收到无效的事件数据');
      }
      if (terminated) throw new Error('AI 流在结束后仍收到事件');
      terminated = event.type === 'end' || event.type === 'error';
      onMessage(event);
    }
    return remainder;
  };

  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      buffer = flushBlocks(buffer);
    }
    buffer += decoder.decode();
    if (buffer.trim()) {
      flushBlocks(`${buffer}\n\n`);
    }
    if (!terminated) throw new Error('AI 流意外断开，未收到结束事件');
  } catch (err) {
    await reader.cancel().catch(() => {});
    throw err;
  } finally {
    reader.releaseLock();
  }
}

export function createBrowserHttpBridge(options: BrowserHttpBridgeOptions = {}): BrowserHttpBridge {
  const baseUrl = options.baseUrl ?? DEV_BRIDGE_BASE_URL;
  const fetchImpl = options.fetchImpl ?? fetch;

  const ipc = createBrowserIpc();

  let eventSource: EventSourceLike | null = null;
  const esFactory =
    options.createEventSource ??
    (typeof EventSource !== 'undefined'
      ? (url: string) => new EventSource(url) as unknown as EventSourceLike
      : undefined);

  if (esFactory) {
    try {
      eventSource = esFactory(`${baseUrl}/events`);
      eventSource.addEventListener('db-changed', (evt) => {
        try {
          const payload = JSON.parse(evt.data);
          ipc.emitEvent('db-changed-event', payload);
        } catch {
          // 忽略异常 SSE 帧
        }
      });
    } catch {
      eventSource = null;
    }
  }

  const invoke = async (cmd: string, args: Record<string, unknown> = {}): Promise<unknown> => {
    const handled = ipc.invokePlugin(cmd, args);
    if (handled !== undefined) return handled;
    switch (cmd) {
      case 'db_subscribe_changes': {
        if (!esFactory) throw new Error('当前浏览器不支持实时变更订阅');
        const cursor = parseChangeCursor(args.sinceSeq);
        const suffix = cursor == null ? '' : `?sinceSeq=${cursor}`;
        const source = esFactory(`${baseUrl}/events${suffix}`);
        const deliver = ipc.subscribe(args.onChange, () => source.close());
        source.addEventListener('db-changed', (event) => {
          deliver(JSON.parse(event.data));
        });
        return null;
      }
      case 'ai_proxy_stream': {
        try {
          const response = await fetchImpl(`${baseUrl}/stream/ai-proxy`, {
            method: 'POST',
            headers: {
              'Content-Type': 'application/json',
              [DEV_BRIDGE_HEADER]: '1',
            },
            body: JSON.stringify({ request: args.request }),
          });
          if (!response.ok) {
            const errPayload = await response.json().catch(() => ({
              code: 'INTERNAL_ERROR',
              kind: 'HttpBridge',
              message: `开发态 HTTP 桥流式请求失败 (HTTP ${response.status})`,
            }));
            throw errPayload;
          }
          await consumeSseJsonStream(response, (event) => {
            ipc.emitToChannel(args.onEvent, event);
          });
          return null;
        } finally {
          ipc.releaseChannel(args.onEvent);
        }
      }
      default: {
        const response = await fetchImpl(`${baseUrl}/invoke`, {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            [DEV_BRIDGE_HEADER]: '1',
          },
          body: JSON.stringify({ cmd, args }),
        });
        if (!response.ok) {
          const errPayload = await response.json().catch(() => ({
            code: 'INTERNAL_ERROR',
            kind: 'HttpBridge',
            message: `开发态 HTTP 桥调用 ${cmd} 失败 (HTTP ${response.status})`,
          }));
          throw errPayload;
        }
        return response.json();
      }
    }
  };

  return {
    invoke,
    transformCallback: ipc.transformCallback,
    unregisterCallback: ipc.unregisterCallback,
    unregisterEventListener: ipc.unregisterEventListener,
    dispose: () => {
      ipc.dispose();
      eventSource?.close();
      eventSource = null;
    },
  };
}

export function installBrowserHttpBridge(
  health: DevBridgeHealth,
  baseUrl = DEV_BRIDGE_BASE_URL,
): boolean {
  if (typeof window === 'undefined') return false;
  const browserWindow = window as unknown as Record<string, unknown>;
  if (browserWindow.__TAURI_INTERNALS__) return false;

  const bridge = createBrowserHttpBridge({ baseUrl });

  browserWindow.__TAURI_INTERNALS__ = {
    invoke: bridge.invoke,
    transformCallback: bridge.transformCallback,
    unregisterCallback: bridge.unregisterCallback,
    metadata: {
      currentWindow: { label: 'main' },
      currentWebview: { windowLabel: 'main', label: 'main' },
    },
  };

  browserWindow.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: bridge.unregisterEventListener,
  };

  browserWindow.__QUESTPILOT_BROWSER_DEV__ = {
    active: true,
    mode: 'http-bridge',
    dbPath: health.dbPath,
    features: health.features,
  };

  console.info(`[QuestPilot] 已连接开发态本地 Rust HTTP 桥（真实 SQLite: ${health.dbPath}）。`);
  return true;
}
