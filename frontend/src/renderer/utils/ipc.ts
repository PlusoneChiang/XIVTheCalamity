type OutboundMessage = {
  type: 'ready' | 'request' | 'stream' | 'ack' | 'cancel' | 'release';
  id: string;
  clientId: string;
  method?: string;
  path?: string;
  body?: unknown;
};

type InboundMessage = {
  type: 'ready' | 'response' | 'event' | 'end';
  id: string;
  clientId: string;
  status?: number | null;
  statusText?: string | null;
  eventType?: string | null;
  data?: unknown;
};

type Send = (value: OutboundMessage, shouldSend?: () => boolean) => void | Promise<void>;
type Listener = (value: ReturnType<typeof event>) => void;
type TauriChannel = { onmessage: (value: unknown) => void };

declare global {
  interface Window {
    __TAURI__: {
      core: {
        Channel: new () => TauriChannel;
        invoke: (command: 'dispatch', args: { message: OutboundMessage; channel: TauriChannel }) => Promise<void>;
      };
    };
    __xivtcCreateIpcClient?: (source: Window) => ReturnType<typeof createClient> | null;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function isInboundMessage(value: unknown): value is InboundMessage {
  if (!isRecord(value) || typeof value.id !== 'string' || typeof value.clientId !== 'string') return false;
  switch (value.type) {
    case 'ready':
      return true;
    case 'event':
      return value.eventType == null || typeof value.eventType === 'string';
    case 'response':
    case 'end':
      return (value.status == null || typeof value.status === 'number')
        && (value.statusText == null || typeof value.statusText === 'string');
    default:
      return false;
  }
}

const readyTimeoutMs = 10000;
const newId = () => globalThis.crypto?.randomUUID?.() || `${Date.now()}-${Math.random()}`;

async function invoke(message: OutboundMessage, receive: (value: unknown) => void) {
  const { Channel, invoke: dispatch } = window.__TAURI__.core;
  const channel = new Channel();
  channel.onmessage = receive;
  await dispatch('dispatch', { message, channel });
}

function event(type: string, data: unknown) {
  return { type, data: JSON.stringify(data ?? null) };
}

function errorData(data: unknown) {
  if (!isRecord(data)) return data;
  const message = (isRecord(data.error) && data.error.message) || data.message || data.errorMessage;
  return message ? { ...data, message, errorMessage: data.errorMessage || message } : data;
}

function createClient(send: Send, clientId = newId()) {
  const pending = new Map<string, {
    sent: boolean;
    resolve: (value: ReturnType<typeof response>) => void;
    reject: (error: unknown) => void;
  }>();
  const streams = new Map<string, ReturnType<typeof openEventStream>>();
  let released = false;

  const notify = (value: OutboundMessage, shouldSend?: () => boolean) => {
    try { Promise.resolve(send(value, shouldSend)).catch(() => {}); } catch { /* 頁面卸載時 Tauri IPC 可能已關閉。 */ }
  };
  const cancel = (id: string) => notify({ type: 'cancel', id, clientId });
  const fail = (error: Error) => {
    pending.forEach(({ reject }) => reject(error));
    pending.clear();
    streams.forEach(stream => {
      stream.dispatch('error', event('error', { message: error.message, errorMessage: error.message }));
      stream.finish();
    });
    streams.clear();
  };

  const receive = (data: InboundMessage) => {
    if (data.clientId !== clientId) return;
    if (data.type === 'response') {
      notify({ type: 'ack', id: data.id, clientId });
      const request = pending.get(data.id);
      if (!request) return;
      pending.delete(data.id);
      request.resolve(response(data.status, data.data, data.statusText));
      return;
    }
    if (data.type === 'end') notify({ type: 'ack', id: data.id, clientId });
    const stream = streams.get(data.id);
    if (!stream) return;
    if (data.type === 'event') {
      const eventType = data.eventType || 'message';
      if (eventType === 'open') {
        if (stream.readyState !== 0) return;
        stream.readyState = 1;
      }
      stream.dispatch(eventType, event(eventType, eventType === 'error' ? errorData(data.data) : data.data));
    }
    if (data.type === 'end') {
      streams.delete(data.id);
      stream.ending = true;
      if (data.status === null || (data.status !== undefined && (data.status < 200 || data.status >= 300))) stream.dispatch('error', event('error', errorData(data.data)));
      stream.finish();
    }
  };

  const request = async (method: string, path: string, body: unknown, signal?: AbortSignal | null) => {
    if (released) throw new Error('IPC 頁面已關閉。');
    const id = newId();
    if (signal?.aborted) throw new DOMException('作業已取消。', 'AbortError');
    return new Promise<ReturnType<typeof response>>((resolve, reject) => {
      const state = {
        sent: false,
        resolve: (value: ReturnType<typeof response>) => { signal?.removeEventListener('abort', abort); resolve(value); },
        reject: (error: unknown) => { signal?.removeEventListener('abort', abort); reject(error); }
      };
      const abort = () => {
        const active = pending.get(id);
        pending.delete(id);
        if (active?.sent) cancel(id);
        reject(new DOMException('作業已取消。', 'AbortError'));
      };
      signal?.addEventListener('abort', abort, { once: true });
      pending.set(id, state);
      Promise.resolve(send({ type: 'request', id, clientId, method, path, ...(body === undefined ? {} : { body }) }, () => {
        const active = pending.get(id);
        if (!active) return false;
        active.sent = true;
        return true;
      })).catch(error => {
        if (pending.get(id) !== state) return;
        pending.delete(id);
        state.reject(error);
      });
    });
  };

  const openEventStream = (path: string) => {
    if (released) throw new Error('IPC 頁面已關閉。');
    const id = newId();
    const listeners = new Map<string, Set<Listener>>();
    const stream = {
      CONNECTING: 0,
      OPEN: 1,
      CLOSED: 2,
      readyState: 0,
      onopen: null as Listener | null,
      onmessage: null as Listener | null,
      onerror: null as Listener | null,
      sent: false,
      ending: false,
      addEventListener(type: string, listener: Listener) {
        if (!listeners.has(type)) listeners.set(type, new Set());
        listeners.get(type)?.add(listener);
      },
      removeEventListener(type: string, listener: Listener) { listeners.get(type)?.delete(listener); },
      dispatch(type: string, value: ReturnType<typeof event>) {
        listeners.get(type)?.forEach(listener => listener(value));
        const handler = type === 'message' ? this.onmessage : type === 'error' ? this.onerror : type === 'open' ? this.onopen : null;
        handler?.(value);
      },
      finish() { this.readyState = 2; },
      close() {
        if (this.readyState === 2) return;
        this.readyState = 2;
        streams.delete(id);
        if (this.sent && !this.ending) cancel(id);
      }
    };
    streams.set(id, stream);
    Promise.resolve(send({ type: 'stream', id, clientId, method: 'GET', path }, () => {
      if (!streams.has(id)) return false;
      stream.sent = true;
      return true;
    })).catch(error => {
      if (!streams.has(id)) return;
      streams.delete(id);
      stream.dispatch('error', event('error', { message: error.message }));
      stream.finish();
    });
    return stream;
  };

  const release = () => {
    if (released) return;
    released = true;
    streams.forEach((stream, id) => { stream.finish(); if (stream.sent) cancel(id); });
    streams.clear();
    pending.forEach((state, id) => { if (state.sent) cancel(id); });
    fail(new Error('IPC 頁面已關閉。'));
    notify({ type: 'release', id: newId(), clientId });
  };

  return { clientId, receive, request, openEventStream, release, fail };
}

function response(status: number | null = 200, data: unknown = null, statusText: string | null = '') {
  return {
    ok: status !== null && status >= 200 && status < 300,
    status,
    statusText,
    json: async () => data,
    text: async () => JSON.stringify(data)
  };
}

function isSettingsFrame() {
  return window.parent !== window && window.frameElement?.id === 'settingsFrame' && window.location.pathname.endsWith('/settings.html');
}

let client: ReturnType<typeof createClient>;
if (window.parent !== window) {
  if (!isSettingsFrame()) throw new Error('只有設定頁 iframe 可以使用 Tauri IPC。');
  const child = window.parent.__xivtcCreateIpcClient?.(window);
  if (!child) throw new Error('設定頁的 IPC 父頁通道尚未就緒。');
  client = child;
} else {
  const clients = new Map<string, ReturnType<typeof createClient>>();
  let readyResolve: (() => void) | undefined;
  let readyReject: (error: Error) => void = () => {};
  const ready = new Promise<void>((resolve, reject) => {
    readyResolve = resolve;
    readyReject = reject;
  });
  function receive(data: unknown) {
    if (!isInboundMessage(data)) return;
    if (data.type === 'ready' && data.id === readyId && data.clientId === topClient.clientId) {
      readyResolve?.();
      return;
    }
    clients.get(data.clientId)?.receive(data);
  }
  const queue: Send = (message, shouldSend = () => true) => ready.then(async () => {
    if (!shouldSend()) return;
    try {
      await invoke(message, receive);
    } catch (error) {
      const { type, id, clientId } = message;
      if (type !== 'request' && type !== 'stream') return;
      receive({
        type: type === 'stream' ? 'end' : 'response',
        id, clientId, status: 500, data: { message: String(error) }
      });
    }
  });
  const topClient = createClient(queue);
  const readyId = newId();
  clients.set(topClient.clientId, topClient);

  window.__xivtcCreateIpcClient = source => {
    const frame = document.getElementById('settingsFrame');
    if (!(frame instanceof HTMLIFrameElement) || frame.contentWindow !== source || !source.location.pathname.endsWith('/settings.html')) return null;
    const child = createClient(queue);
    clients.set(child.clientId, child);
    const release = child.release;
    child.release = () => {
      release();
      clients.delete(child.clientId);
    };
    return child;
  };

  const timeout = setTimeout(() => readyReject(new Error('IPC 初始化逾時')), readyTimeoutMs);
  ready.then(
    () => clearTimeout(timeout),
    error => {
      clearTimeout(timeout);
      clients.forEach(value => value.fail(error));
    }
  );
  invoke({ type: 'ready', id: readyId, clientId: topClient.clientId }, receive).catch(error => {
    readyReject(new Error(String(error)));
  });
  client = topClient;
}

window.addEventListener('pagehide', () => client.release(), { once: true });

export function ipcFetch(path: string, options: { method?: string; body?: unknown; signal?: AbortSignal | null; headers?: HeadersInit } = {}) {
  const method = options.method || 'GET';
  let body = options.body;
  if (typeof body === 'string') {
    try { body = JSON.parse(body); } catch { /* IPC body 僅支援 JSON。 */ }
  }
  return client.request(method, path, body, options.signal);
}

export function openEventStream(path: string) {
  return client.openEventStream(path);
}
