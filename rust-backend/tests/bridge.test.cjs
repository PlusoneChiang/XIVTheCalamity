const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { runInNewContext } = require('node:vm');
const { test } = require('node:test');

test('Tauri 橋接沿用頁面 IPC 格式', async () => {
  const closed = new WeakSet();
  const window = { __TAURI__: { core: {
    Channel: class {},
    invoke: async (command, { message, channel }) => {
      assert.equal(command, 'dispatch');
      assert.equal(message.clientId, 'settings');
      assert.ok(!closed.has(channel), 'Tauri 已關閉這個 Channel');
      try {
        if (message.type === 'ready') {
          channel.onmessage({ ...message, type: 'ready' });
        } else if (message.type === 'request') {
          channel.onmessage({ ...message, type: 'response', status: 200, data: { items: [] } });
        } else {
          throw new Error('模擬 IPC 錯誤');
        }
      } finally {
        closed.add(channel);
      }
    }
  }}};
  runInNewContext(readFileSync(join(__dirname, '../src/bridge.js'), 'utf8'), { window });
  const packets = [];
  window.external.receiveMessage(raw => packets.push(JSON.parse(raw)));
  window.external.sendMessage(JSON.stringify({ type: 'ready', id: '1', clientId: 'settings' }));
  window.external.sendMessage(JSON.stringify({ type: 'request', id: '2', clientId: 'settings', path: '/api/news' }));
  window.external.sendMessage(JSON.stringify({ type: 'stream', id: '3', clientId: 'settings' }));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(packets[0], { type: 'ready', id: '1', clientId: 'settings' });
  assert.equal(packets[1].type, 'response');
  assert.equal(packets[1].id, '2');
  assert.deepEqual(packets[1].data, { items: [] });
  assert.equal(packets[2].type, 'end');
  assert.equal(packets[2].id, '3');
  assert.equal(packets[2].clientId, 'settings');
  assert.equal(packets[2].status, 500);
});
