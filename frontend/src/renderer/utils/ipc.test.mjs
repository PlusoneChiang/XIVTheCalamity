import assert from 'node:assert/strict';

const sent = [];
let receive;
globalThis.document = { querySelector: () => null };
globalThis.window = {
  external: {
    sendMessage: message => sent.push(JSON.parse(message)),
    receiveMessage: listener => { receive = value => listener(JSON.stringify(value)); }
  },
  addEventListener() {}
};
window.parent = window;

const { ipcFetch } = await import('./ipc.ts');
const ready = sent.shift();
assert.equal(ready.type, 'ready');
receive(ready);

const reply = ipcFetch('/api/config');
await Promise.resolve();
const request = sent.shift();
assert.equal(request.type, 'request');
assert.equal(request.clientId, ready.clientId);
receive(null);
receive({ ...request, type: 'response', status: '200' });
await Promise.resolve();
assert.equal(sent.length, 0);
receive({ ...request, type: 'response', status: 200, data: { success: true } });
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
