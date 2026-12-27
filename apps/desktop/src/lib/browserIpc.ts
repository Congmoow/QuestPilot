/** 两种浏览器模式共用的 Tauri 窗口、事件和 Channel 生命周期。 */
interface EventListenerEntry {
  eventId: number;
  event: string;
  callbackId: number;
}

interface BrowserChannel {
  id?: number;
  onmessage?: (message: unknown) => void;
  toJSON?: () => string;
}

function callbackId(channel: BrowserChannel): number | undefined {
  if (typeof channel.id === 'number') return channel.id;
  const match = channel.toJSON?.().match(/^__CHANNEL__:(\d+)$/);
  return match ? Number(match[1]) : undefined;
}

export function parseChangeCursor(cursor: unknown): number | null {
  if (cursor == null) return null;
  if (typeof cursor !== 'number' || !Number.isSafeInteger(cursor) || cursor < 0) {
    throw new Error('变更游标必须是非负整数');
  }
  return cursor;
}

export function createBrowserIpc() {
  let maximized = false;
  let nextCallbackId = 1;
  let nextEventId = 1;
  const callbacks = new Map<
    number,
    { fn: (payload: unknown) => void; once: boolean; index: number }
  >();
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

  const subscriptions = new Map<number | BrowserChannel, () => void>();

  function emitToChannel(arg: unknown, message: unknown) {
    if (!arg || typeof arg !== 'object') return;
    const channel = arg as BrowserChannel;
    if (typeof channel.onmessage === 'function') {
      channel.onmessage(message);
      return;
    }
    const id = callbackId(channel);
    const entry = id === undefined ? undefined : callbacks.get(id);
    if (entry) entry.fn({ message, index: entry.index++ });
  }

  function subscribe(channel: unknown, close: () => void) {
    if (!channel || typeof channel !== 'object') {
      close();
      throw new Error('缺少有效的变更接收通道');
    }
    const id = callbackId(channel);
    if (
      typeof (channel as BrowserChannel).onmessage !== 'function' &&
      (id === undefined || !callbacks.has(id))
    ) {
      close();
      throw new Error('变更接收通道未注册');
    }
    const key = id ?? channel;
    subscriptions.get(key)?.();
    subscriptions.set(key, close);
    return (payload: unknown) => {
      if (subscriptions.get(key) === close) emitToChannel(channel, payload);
    };
  }

  function invokePlugin(cmd: string, args: Record<string, unknown>) {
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
      default:
        return undefined;
    }
  }

  return {
    invokePlugin,
    emitEvent,
    emitToChannel,
    releaseChannel(channel: unknown) {
      if (!channel || typeof channel !== 'object') return;
      const id = callbackId(channel);
      if (id !== undefined) callbacks.delete(id);
    },
    subscribe,
    transformCallback: (callback?: (payload: unknown) => void, once = false) => {
      const id = nextCallbackId++;
      if (typeof callback === 'function') {
        callbacks.set(id, { fn: callback, once, index: 0 });
      }
      return id;
    },
    unregisterCallback: (id: number) => {
      callbacks.delete(id);
      subscriptions.get(id)?.();
      subscriptions.delete(id);
      for (const [key, listener] of eventListeners) {
        if (listener.callbackId === id) eventListeners.delete(key);
      }
    },
    unregisterEventListener: (_event: string, eventId: number) => {
      eventListeners.delete(eventId);
    },
    dispose() {
      for (const close of subscriptions.values()) close();
      subscriptions.clear();
      callbacks.clear();
      eventListeners.clear();
    },
  };
}
