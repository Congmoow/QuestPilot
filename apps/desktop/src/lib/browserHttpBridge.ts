import type { AiProxyStreamEvent } from '@questpilot/bindings';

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

interface EventListenerEntry {
  eventId: number;
  event: string;
  callbackId: number;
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

function deliverToChannel(
  channelArg: unknown,
  callbacks: Map<number, { fn: (payload: unknown) => void; once: boolean }>,
  message: unknown,
) {
  if (channelArg && typeof channelArg === 'object') {
    const maybeChannel = channelArg as {
      onmessage?: (msg: unknown) => void;
      toJSON?: () => string;
    };
    if (typeof maybeChannel.onmessage === 'function') {
      maybeChannel.onmessage(message);
      return;
    }
    if (typeof maybeChannel.toJSON === 'function') {
      const serialized = maybeChannel.toJSON();
      const match = serialized.match(/^__CHANNEL__:(\d+)$/);
      if (match) {
        callbacks.get(Number(match[1]))?.fn({ message });
      }
    }
  }
}

async function consumeSseJsonStream(
  response: Response,
  onMessage: (payload: AiProxyStreamEvent) => void,
): Promise<void> {
  if (!response.body) return;
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';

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
      try {
        onMessage(JSON.parse(joined) as AiProxyStreamEvent);
      } catch {
        // 忽略非 JSON 心跳块
      }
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
  } finally {
    reader.releaseLock();
  }
}

export function createBrowserHttpBridge(options: BrowserHttpBridgeOptions = {}): BrowserHttpBridge {
  const baseUrl = options.baseUrl ?? DEV_BRIDGE_BASE_URL;
  const fetchImpl = options.fetchImpl ?? fetch;

  let maximized = false;
  let nextCallbackId = 1;
  let nextEventId = 1;
  const callbacks = new Map<number, { fn: (payload: unknown) => void; once: boolean }>();
  const eventListeners = new Map<number, EventListenerEntry>();

  const emitEvent = (event: string, payload: unknown) => {
    for (const listener of Array.from(eventListeners.values())) {
      if (listener.event !== event) continue;
      const entry = callbacks.get(listener.callbackId);
      if (!entry) continue;
      if (entry.once) {
        callbacks.delete(listener.callbackId);
        eventListeners.delete(listener.eventId);
      }
      entry.fn({ event, id: listener.eventId, payload });
    }
  };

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
          emitEvent('db-changed-event', payload);
        } catch {
          // 忽略异常 SSE 帧
        }
      });
    } catch {
      eventSource = null;
    }
  }

  const invoke = async (cmd: string, args: Record<string, unknown> = {}): Promise<unknown> => {
    switch (cmd) {
      case 'plugin:window|is_maximized':
        return maximized;
      case 'plugin:window|toggle_maximize':
        maximized = !maximized;
        return null;
      case 'plugin:window|maximize':
        maximized = true;
        return null;
      case 'plugin:window|unmaximize':
        maximized = false;
        return null;
      case 'plugin:window|minimize':
      case 'plugin:window|close':
      case 'plugin:window|start_dragging':
        return null;
      case 'plugin:event|listen': {
        const event = String(args.event ?? '');
        const callbackId = Number(args.handler ?? 0);
        const eventId = nextEventId++;
        eventListeners.set(eventId, { eventId, event, callbackId });
        return eventId;
      }
      case 'plugin:event|unlisten': {
        eventListeners.delete(Number(args.eventId ?? 0));
        return null;
      }
      case 'plugin:event|emit': {
        emitEvent(String(args.event ?? ''), args.payload);
        return null;
      }
      case 'ai_proxy_stream': {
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
          deliverToChannel(args.onEvent, callbacks, event);
        });
        return null;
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
    transformCallback: (callback?: (payload: unknown) => void, once = false) => {
      const id = nextCallbackId++;
      if (typeof callback === 'function') {
        callbacks.set(id, { fn: callback, once });
      }
      return id;
    },
    unregisterCallback: (id: number) => {
      callbacks.delete(id);
    },
    unregisterEventListener: (_event: string, eventId: number) => {
      eventListeners.delete(eventId);
    },
    dispose: () => {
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
