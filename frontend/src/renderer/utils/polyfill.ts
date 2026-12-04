import type { AppConfig, ConfigChanged } from './contracts.ts';
import { Buffer } from 'buffer';
import { ipcFetch, openEventStream } from './ipc.ts';

type BridgeOptions = Parameters<typeof ipcFetch>[1];
type UpdateInfo = { updateAvailable: boolean; version: string; releaseNotes?: unknown };
type UpdateAvailable = Pick<UpdateInfo, 'version' | 'releaseNotes'>;
type UpdateProgress = { percent: number; bytesPerSecond: number };
type UpdateError = { message: string; operation?: string };
type BridgeEvents = {
  'config-changed': ConfigChanged;
  'config-updated': AppConfig;
  'app-update:download-progress': UpdateProgress;
};

declare global {
  interface Window {
    Buffer: typeof Buffer;
    xivtc: ReturnType<typeof installBridge>;
    _lastSubscriptionType?: number;
    _lastRemainSeconds?: number;
    _appVersionText?: string;
  }
}

export function apiFetch(path: string, options: BridgeOptions = {}) {
  return ipcFetch(path, options);
}

window.Buffer = Buffer;
console.log('[Polyfill] Global Buffer initialized');

function installBridge() {
  let eventSource: ReturnType<typeof openEventStream> | undefined;
  const eventListeners = new Map<string, Array<(data: any) => void>>();

  async function apiCall(path: string, method = 'POST', body: unknown = null) {
    const options: BridgeOptions = {
      method: method,
      headers: {
        'Content-Type': 'application/json'
      }
    };
    if (body) {
      options.body = JSON.stringify(body);
    }
    try {
      const res = await apiFetch(path, options);
      if (!res.ok) {
        let errData: any;
        try { errData = await res.json(); } catch(e) {}
        return {
          success: false,
          ok: false,
          status: res.status,
          statusText: res.statusText,
          data: errData
        };
      }
      // shortcut: 既有端點共用動態 JSON，待端點逐一建立資料契約後移除此相容型別。
      const data: any = await res.json();
      return {
        success: true,
        ok: true,
        status: res.status,
        statusText: res.statusText,
        data: data
      };
    } catch(e) {
      return {
        success: false,
        ok: false,
        status: 500,
        statusText: 'IPC Error',
        error: e instanceof Error ? e.message : String(e)
      };
    }
  }

  let currentUpdateInfo: UpdateInfo | null = null;
  let checkingListeners: Array<() => void> = [];
  let availableListeners: Array<(data: UpdateAvailable) => void> = [];
  let notAvailableListeners: Array<() => void> = [];
  let progressListeners: Array<(data: UpdateProgress) => void> = [];
  let downloadedListeners: Array<(data: Pick<UpdateInfo, 'version'>) => void> = [];
  let errorListeners: Array<(data: UpdateError) => void> = [];

  const bridge = {
    backend: {
      call: async (endpoint: string, options: BridgeOptions = {}) => {
        const method = options.method || 'GET';
        let body = options.body;
        if (body && typeof body === 'string') {
          try { body = JSON.parse(body); } catch(e) {}
        }
        return await apiCall(endpoint, method, body);
      }
    },
    storage: {
      save: async (type: string, data: unknown) => {
        const res = await apiCall('/api/storage/save', 'POST', { type, data });
        return res.data || { success: false, error: res.error || 'Failed' };
      },
      load: async (type: string) => {
        const res = await apiCall('/api/storage/load', 'POST', { type });
        return res.data || { success: false, data: null, error: res.error || 'Failed' };
      },
      delete: async (type: string) => {
        const res = await apiCall('/api/storage/delete', 'POST', { type });
        return res.data || { success: false, error: res.error || 'Failed' };
      }
    },
    selectDirectory: async (options?: { title?: string; defaultPath?: string; buttonLabel?: string }) => {
      const res = await apiCall('/api/app/select-directory', 'POST', options);
      if (res.success && res.data) {
        return res.data;
      }
      return { success: false, canceled: true };
    },
    openExternal: async (url: string) => {
      const res = await apiCall('/api/shell/open-external', 'POST', { url });
      if (res.status === 400 && res.data?.message) window.alert(res.data.message);
      if (res.success && res.data) return res.data;
      return { success: false, message: res.error || res.statusText || 'Failed to open external link' };
    },
    getVersion: async () => {
      const res = await apiCall('/api/app/get-version', 'GET');
      return res.data || { appName: 'XIVTheCalamity', version: '2.0.0' };
    },
    openLogFolder: async () => {
      const res = await apiCall('/api/app/open-log-folder', 'POST');
      if (res.success && res.data) return res.data;
      return { success: false, message: res.error || res.statusText || 'Failed to open log folder' };
    },
    getPlatform: () => {
      try {
        const params = new URLSearchParams(window.location.search);
        const p = params.get('platform');
        if (p === 'darwin' || p === 'win32' || p === 'linux') {
          return p;
        }
      } catch (e) {
        console.warn('[Polyfill] Failed to parse platform query parameter:', e);
      }
      const ua = window.navigator.userAgent.toLowerCase();
      if (ua.includes('macintosh') || ua.includes('mac os x')) return 'darwin';
      if (ua.includes('windows') || ua.includes('win32')) return 'win32';
      return 'linux';
    },
    closeWindow: async () => {
      const res = await apiCall('/api/window/close', 'POST');
      if (res.success && res.data) return res.data;
      return { success: false, message: res.error || res.statusText || 'Failed to close window' };
    },
    createDirectory: async (path: string) => {
      const res = await apiCall('/api/app/create-directory', 'POST', { url: path });
      if (res.success && res.data) return res.data;
      return { success: false, message: res.error || res.statusText || 'Failed to create directory' };
    },
    validateGameDirectory: async (path: string) => {
      const res = await apiCall('/api/app/validate-game-directory', 'POST', { url: path });
      if (res.success && res.data) return res.data;
      return { valid: false, reason: res.error || res.statusText || 'Failed to validate game directory' };
    },
    showMessageBox: async (options: { type?: string; title?: string; message?: string; detail?: string; buttons?: string[] }) => {
      const res = await apiCall('/api/dialog/show-message-box', 'POST', options);
      return res.data || { response: 0 };
    },
    events: {
      send: async (eventName: string, data: unknown) => {
        return await apiCall('/api/events/broadcast', 'POST', { eventName, data });
      },
      on: <K extends keyof BridgeEvents>(eventName: K, callback: (data: BridgeEvents[K]) => void) => {
        if (!eventSource) {
          eventSource = openEventStream('/api/events/stream');
          eventSource.onmessage = (e) => {
            try {
              const evt = JSON.parse(e.data);
              eventListeners.get(evt.eventName)?.forEach(cb => cb(evt.data));
            } catch (err) {
              console.error('[PhotinoBridge] Error parsing event:', err);
            }
          };
        }
        const listeners = eventListeners.get(eventName);
        if (listeners) listeners.push(callback);
        else eventListeners.set(eventName, [callback]);
      },
      off: (eventName: string) => {
        eventListeners.delete(eventName);
      }
    },
    updater: {
      check: async () => {
        checkingListeners.forEach(cb => cb());
        const res = await apiCall('/api/update/check', 'GET');
        if (!res.success || !res.data || !res.data.success) {
          const errMsg = res.error || (res.data && res.data.message) || 'Unknown error';
          errorListeners.forEach(cb => cb({ message: errMsg }));
          return { success: false, error: errMsg };
        }
        
        const info = res.data.data;
        if (info && info.updateAvailable) {
          currentUpdateInfo = info;
          availableListeners.forEach(cb => cb({
            version: info.version,
            releaseNotes: info.releaseNotes
          }));
          return { success: true, updateAvailable: true };
        } else {
          notAvailableListeners.forEach(cb => cb());
          return { success: true, updateAvailable: false };
        }
      },
      download: async () => {
        if (!currentUpdateInfo || !currentUpdateInfo.updateAvailable) {
          errorListeners.forEach(cb => cb({ message: 'No update available to download' }));
          return;
        }
        const res = await apiCall('/api/update/download', 'POST');
        if (!res.success) {
          errorListeners.forEach(cb => cb({ message: res.error || 'Failed to start download' }));
        }
      },
      install: async () => {
        const res = await apiCall('/api/update/install', 'POST');
        if (!res.success) {
          errorListeners.forEach(cb => cb({
            operation: 'install',
            message: res.data?.error?.details || res.data?.error?.message || res.error || 'Failed to install update'
          }));
        }
      },
      onChecking: (cb: () => void) => { checkingListeners.push(cb); return () => { checkingListeners = checkingListeners.filter(x => x !== cb); }; },
      onAvailable: (cb: (data: UpdateAvailable) => void) => { availableListeners.push(cb); return () => { availableListeners = availableListeners.filter(x => x !== cb); }; },
      onNotAvailable: (cb: () => void) => { notAvailableListeners.push(cb); return () => { notAvailableListeners = notAvailableListeners.filter(x => x !== cb); }; },
      onProgress: (cb: (data: UpdateProgress) => void) => { progressListeners.push(cb); return () => { progressListeners = progressListeners.filter(x => x !== cb); }; },
      onDownloaded: (cb: (data: Pick<UpdateInfo, 'version'>) => void) => { downloadedListeners.push(cb); return () => { downloadedListeners = downloadedListeners.filter(x => x !== cb); }; },
      onError: (cb: (data: UpdateError) => void) => { errorListeners.push(cb); return () => { errorListeners = errorListeners.filter(x => x !== cb); }; }
    },
    isDevMode: () => isDevMode
  };

  // Live DevMode state tracking
  let isDevMode = false;

  // Block context menu and dev tools keyboard shortcuts on the frontend if dev mode is disabled
  document.addEventListener('contextmenu', (e) => {
    if (!isDevMode) {
      e.preventDefault();
    }
  });

  document.addEventListener('keydown', (e) => {
    if (!isDevMode) {
      // F12 key
      if (e.key === 'F12') {
        e.preventDefault();
        return;
      }
      
      // Ctrl+Shift+I, Ctrl+Shift+J, Ctrl+Shift+C (Windows/Linux)
      // Cmd+Option+I, Cmd+Option+J, Cmd+Option+C (macOS)
      const isCmdOrCtrl = e.ctrlKey || e.metaKey;
      const isOptionOrShift = e.shiftKey || e.altKey;
      if (isCmdOrCtrl && isOptionOrShift && (e.key === 'i' || e.key === 'I' || e.key === 'j' || e.key === 'J' || e.key === 'c' || e.key === 'C')) {
        e.preventDefault();
        return;
      }
      
      // Ctrl+U (View Source)
      if (isCmdOrCtrl && (e.key === 'u' || e.key === 'U')) {
        e.preventDefault();
        return;
      }
    }
  });

  function updateLocalDevMode(config: AppConfig) {
    if (config && config.launcher) {
      isDevMode = !!config.launcher.developmentMode;
      console.log('[Polyfill] Local devMode updated to:', isDevMode);
    }
  }

  // Fetch initial configuration from backend
  apiFetch('/api/config')
    .then(res => res.json())
    .then(json => {
      if (json && typeof json === 'object' && 'success' in json && json.success && 'data' in json && json.data) {
        updateLocalDevMode(json.data as AppConfig);
      }
    })
    .catch(err => console.error('[Polyfill] Failed to fetch initial config:', err));

  // Listen to live config updates from backend
  bridge.events.on('config-updated', (config) => {
    updateLocalDevMode(config);
  });

  // Listen to live app update download progress
  bridge.events.on('app-update:download-progress', (data) => {
    if (data) {
      progressListeners.forEach(cb => cb({
        percent: data.percent,
        bytesPerSecond: data.bytesPerSecond
      }));
      
      if (data.percent >= 100) {
        downloadedListeners.forEach(cb => cb({
          version: currentUpdateInfo ? currentUpdateInfo.version : ''
        }));
      }
    }
  });

  // Global event interceptor for context menu
  document.addEventListener('contextmenu', (e) => {
    if (!isDevMode) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

  // Global event interceptor for developer tools keyboard shortcuts
  document.addEventListener('keydown', (e) => {
    if (isDevMode) return;

    // Block F12, Ctrl+Shift+I, Cmd+Option+I
    const isF12 = e.key === 'F12' || e.keyCode === 123;
    const isCtrlShiftI = (e.ctrlKey || e.metaKey) && e.shiftKey && (e.key === 'i' || e.key === 'I' || e.keyCode === 73);
    const isCmdOptI = e.metaKey && e.altKey && (e.key === 'i' || e.key === 'I' || e.keyCode === 73);

    if (isF12 || isCtrlShiftI || isCmdOptI) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

  console.log('[Polyfill] window.xivtc polyfill successfully initialized');
  return bridge;
}

if (!window.xivtc) window.xivtc = installBridge();
