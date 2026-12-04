// 讓登入頁和設定頁沿用既有 IPC 訊息格式。
(() => {
  let listener;
  const external = window.external ?? {};
  if (!window.external) Object.defineProperty(window, 'external', { value: external });

  external.receiveMessage = callback => { listener = callback; };
  external.sendMessage = raw => {
    const { Channel, invoke } = window.__TAURI__.core;
    if (raw.startsWith('resize-to:')) return;
    const message = JSON.parse(raw);
    // Rust 端釋放 Channel 時，Tauri 會移除此命令的 JavaScript callback。
    const channel = new Channel();
    channel.onmessage = value => listener?.(JSON.stringify(value));
    invoke('dispatch', { message, channel }).catch(error => {
      const { id, clientId, type } = message;
      if (type !== 'request' && type !== 'stream') return;
      listener?.(JSON.stringify({
        id, clientId, type: type === 'stream' ? 'end' : 'response',
        status: 500, data: { message: String(error) }
      }));
    });
  };
})();
