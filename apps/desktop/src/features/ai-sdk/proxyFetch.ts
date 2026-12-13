import api, { type AiProxyStreamEvent, type AiProxyStreamRequest } from '../../api';

export interface ProxyFetchTransport {
  streamProxy: (
    request: AiProxyStreamRequest,
    onEvent: (event: AiProxyStreamEvent) => void,
  ) => Promise<void>;
  abortProxyStream: (requestId: string) => Promise<boolean>;
}

const DEFAULT_TRANSPORT: ProxyFetchTransport = {
  streamProxy: (request, onEvent) => api.ai.streamProxy(request, onEvent),
  abortProxyStream: (requestId) => api.ai.abortProxyStream(requestId),
};

let proxyRequestCounter = 0;

function createRequestId(): string {
  proxyRequestCounter += 1;
  return `ai-proxy-${Date.now()}-${proxyRequestCounter}`;
}

export function decodeBase64ToBytes(base64: string): Uint8Array<ArrayBuffer> {
  const binary = globalThis.atob(base64);
  const buffer = new ArrayBuffer(binary.length);
  const bytes = new Uint8Array(buffer);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

function normalizeHeaders(input?: HeadersInit): Record<string, string> {
  const result: Record<string, string> = {};
  if (!input) return result;
  if (input instanceof Headers) {
    input.forEach((value, key) => {
      result[key] = value;
    });
    return result;
  }
  if (Array.isArray(input)) {
    for (const [key, value] of input) {
      result[key] = value;
    }
    return result;
  }
  for (const [key, value] of Object.entries(input)) {
    if (value !== undefined) {
      result[key] = String(value);
    }
  }
  return result;
}

async function normalizeBody(body: BodyInit | null | undefined): Promise<string | null> {
  if (body == null) return null;
  if (typeof body === 'string') return body;
  if (body instanceof URLSearchParams) return body.toString();
  if (body instanceof Blob) return await body.text();
  if (body instanceof ArrayBuffer) return new TextDecoder().decode(new Uint8Array(body));
  if (ArrayBuffer.isView(body)) {
    return new TextDecoder().decode(new Uint8Array(body.buffer, body.byteOffset, body.byteLength));
  }
  return String(body);
}

function createAbortError(): Error {
  const err = new Error('已取消生成');
  err.name = 'AbortError';
  return err;
}

/**
 * 构造符合 Web Fetch API 契约的自定义 `fetch`，底层经由 Rust `ai_proxy_stream` + Tauri `Channel`
 * 注入真实 OS 密钥链 API Key 并无损回传 SSE 原始字节流，同时将 `AbortSignal` 实时透传为 Rust 侧断流。
 */
export function createTauriProxyFetch(
  options: { timeoutSecs?: number; transport?: ProxyFetchTransport } = {},
): typeof fetch {
  const transport = options.transport ?? DEFAULT_TRANSPORT;
  const timeoutSecs = options.timeoutSecs;

  return (async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
    const method = (
      init?.method ??
      (typeof Request !== 'undefined' && input instanceof Request ? input.method : 'POST')
    ).toUpperCase();
    const signal =
      init?.signal ??
      (typeof Request !== 'undefined' && input instanceof Request ? input.signal : undefined);

    if (signal?.aborted) {
      throw createAbortError();
    }

    const requestId = createRequestId();
    const mergedHeaders = normalizeHeaders(
      typeof Request !== 'undefined' && input instanceof Request ? input.headers : undefined,
    );
    Object.assign(mergedHeaders, normalizeHeaders(init?.headers));

    const bodyText =
      init?.body !== undefined
        ? await normalizeBody(init.body)
        : typeof Request !== 'undefined' && input instanceof Request && method !== 'GET'
          ? await input.text()
          : null;

    return await new Promise<Response>((resolveResponse, rejectResponse) => {
      let settledResponse = false;
      let streamClosed = false;
      let streamController: ReadableStreamDefaultController<Uint8Array<ArrayBuffer>> | null = null;
      const pendingChunks: Uint8Array<ArrayBuffer>[] = [];

      const cleanupAbort = () => {
        if (signal) {
          signal.removeEventListener('abort', handleAbort);
        }
      };

      const closeStreamCleanly = () => {
        if (streamClosed) return;
        streamClosed = true;
        cleanupAbort();
        if (streamController) {
          try {
            streamController.close();
          } catch {
            // 流已被消费方取消或关闭
          }
        }
      };

      const failStream = (err: Error) => {
        if (streamClosed) return;
        streamClosed = true;
        cleanupAbort();
        if (!settledResponse) {
          settledResponse = true;
          rejectResponse(err);
          return;
        }
        if (streamController) {
          try {
            streamController.error(err);
          } catch {
            // 忽略重复错误
          }
        }
      };

      const handleAbort = () => {
        void transport.abortProxyStream(requestId).catch(() => {});
        failStream(createAbortError());
      };

      if (signal) {
        signal.addEventListener('abort', handleAbort, { once: true });
      }

      const bodyStream = new ReadableStream<Uint8Array<ArrayBuffer>>({
        start(controller) {
          streamController = controller;
          while (pendingChunks.length > 0) {
            const chunk = pendingChunks.shift();
            if (chunk) controller.enqueue(chunk);
          }
        },
        cancel() {
          if (!streamClosed) {
            streamClosed = true;
            cleanupAbort();
            void transport.abortProxyStream(requestId).catch(() => {});
          }
        },
      });

      const handleProxyEvent = (event: AiProxyStreamEvent) => {
        if (streamClosed) return;

        if (event.type === 'response') {
          if (settledResponse) return;
          settledResponse = true;
          const responseHeaders = new Headers();
          for (const [k, v] of Object.entries(event.headers ?? {})) {
            responseHeaders.set(k, v);
          }
          resolveResponse(
            new Response(bodyStream, {
              status: event.status,
              headers: responseHeaders,
            }),
          );
          return;
        }

        if (event.type === 'chunk') {
          const bytes = decodeBase64ToBytes(event.data);
          if (bytes.byteLength === 0) return;
          if (streamController) {
            streamController.enqueue(bytes);
          } else {
            pendingChunks.push(bytes);
          }
          return;
        }

        if (event.type === 'end') {
          if (!settledResponse) {
            settledResponse = true;
            resolveResponse(new Response(bodyStream, { status: 200 }));
          }
          closeStreamCleanly();
          return;
        }

        if (event.type === 'error') {
          const isAbort = event.message.includes('已取消');
          failStream(isAbort ? createAbortError() : new Error(event.message || '流式请求失败'));
        }
      };

      void transport
        .streamProxy(
          {
            requestId,
            method,
            url,
            headers: mergedHeaders,
            body: bodyText,
            timeoutSecs: timeoutSecs ?? null,
          },
          handleProxyEvent,
        )
        .then(() => {
          // 防止代理命令提前结束却未发出 End 事件造成流永久挂起
          if (!streamClosed) {
            if (!settledResponse) {
              failStream(new Error('AI 代理连接意外结束，未收到响应头'));
            } else {
              closeStreamCleanly();
            }
          }
        })
        .catch((err: unknown) => {
          const message = err instanceof Error ? err.message : String(err || 'AI 安全代理调用失败');
          failStream(new Error(message));
        });
    });
  }) as typeof fetch;
}
