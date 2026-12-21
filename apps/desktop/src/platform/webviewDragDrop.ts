export type WebviewDragDropPayload =
  | { type: 'enter'; paths: string[]; position: { x: number; y: number } }
  | { type: 'over'; position: { x: number; y: number } }
  | { type: 'drop'; paths: string[]; position: { x: number; y: number } }
  | { type: 'leave' };

export type WebviewDragDropEvent = {
  payload: WebviewDragDropPayload;
};

export type WebviewDragDropHandler = (event: WebviewDragDropEvent) => void;

export interface SubscribeWebviewDragDropOptions {
  onError?: (error: unknown) => void;
}

const isTauriRuntime = (): boolean =>
  typeof window !== 'undefined' &&
  '__TAURI_INTERNALS__' in window &&
  Boolean((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__);

/**
 * 订阅桌面 WebView 原生文件拖拽事件。
 * 非 Tauri 浏览器环境下安全退化为 no-op，并保证异步订阅完成前卸载时自动注销监听。
 */
export function subscribeWebviewDragDrop(
  handler: WebviewDragDropHandler,
  options?: SubscribeWebviewDragDropOptions,
): () => void {
  if (!isTauriRuntime()) {
    return () => {};
  }

  let cancelled = false;
  let unlisten: (() => void) | null = null;

  void import('@tauri-apps/api/webview')
    .then(({ getCurrentWebview }) =>
      getCurrentWebview().onDragDropEvent((event) => {
        handler(event as WebviewDragDropEvent);
      }),
    )
    .then((cleanup) => {
      if (cancelled) {
        cleanup();
      } else {
        unlisten = cleanup;
      }
    })
    .catch((err) => {
      options?.onError?.(err);
    });

  return () => {
    cancelled = true;
    unlisten?.();
  };
}
