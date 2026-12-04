import assert from 'node:assert/strict';

const sent = [];
const channels = new WeakMap();
globalThis.HTMLIFrameElement = class {};
const settingsFrame = new HTMLIFrameElement();
settingsFrame.contentWindow = { location: { pathname: '/settings.html' } };
globalThis.document = { getElementById: id => id === 'settingsFrame' ? settingsFrame : null };
globalThis.window = {
  __TAURI__: {
    core: {
      Channel: class {},
      async invoke(command, { message, channel }) {
        assert.equal(command, 'dispatch');
        assert.equal(typeof message, 'object');
        sent.push(message);
        channels.set(message, channel);
        if (message.path === '/api/failing') throw new Error('模擬 Tauri invoke 拒絕');
      }
    }
  },
  addEventListener() {}
};
window.parent = window;
const receive = (message, data) => channels.get(message).onmessage(data);

const { ipcFetch, openEventStream } = await import('./ipc.ts');
const ready = sent.shift();
assert.equal(ready.type, 'ready');
receive(ready, ready);

const reply = ipcFetch('/api/config');
await Promise.resolve();
const request = sent.shift();
assert.equal(request.type, 'request');
assert.equal(request.clientId, ready.clientId);
receive(request, null);
receive(request, { ...request, type: 'response', status: '200' });
await Promise.resolve();
assert.equal(sent.length, 0);
receive(request, { ...request, type: 'response', status: 200, data: { success: true } });
assert.deepEqual(await (await reply).json(), { success: true });
assert.equal(sent.shift().type, 'ack');

const controller = new AbortController();
const cancelled = ipcFetch('/api/config', { signal: controller.signal });
await Promise.resolve();
const active = sent.shift();
controller.abort();
await assert.rejects(cancelled, { name: 'AbortError' });
const cancel = sent.shift();
assert.equal(cancel.type, 'cancel');
assert.equal(cancel.id, active.id);

const stream = openEventStream('/api/update/install');
const progress = [];
stream.addEventListener('progress', event => progress.push(JSON.parse(event.data)));
await Promise.resolve();
const streamRequest = sent.shift();
assert.equal(streamRequest.type, 'stream');
receive(streamRequest, { ...streamRequest, type: 'event', eventType: 'open' });
assert.equal(stream.readyState, stream.OPEN);
receive(streamRequest, { ...streamRequest, type: 'event', eventType: 'progress', data: { percentage: 50 } });
assert.deepEqual(progress, [{ percentage: 50 }]);
receive(streamRequest, { ...streamRequest, type: 'end', status: 200 });
assert.equal(stream.readyState, stream.CLOSED);
await Promise.resolve();
assert.equal(sent.shift().type, 'ack');

const failed = await ipcFetch('/api/failing');
assert.equal(failed.status, 500);
assert.match((await failed.json()).message, /模擬 Tauri invoke 拒絕/);
assert.equal(sent.shift().type, 'request');
assert.equal(sent.shift().type, 'ack');

assert.equal(window.__xivtcCreateIpcClient({ location: { pathname: '/settings.html' } }), null);
const settings = window.__xivtcCreateIpcClient(settingsFrame.contentWindow);
const settingsRequest = settings.request('GET', '/api/config');
await Promise.resolve();
const requestFromFrame = sent.shift();
assert.notEqual(requestFromFrame.clientId, ready.clientId);
settings.release();
await assert.rejects(settingsRequest, /IPC 頁面已關閉/);
assert.deepEqual(sent.map(message => [message.type, message.clientId]), [
  ['cancel', requestFromFrame.clientId], ['release', requestFromFrame.clientId]
]);
