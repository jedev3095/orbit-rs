const ts = async () => (await (await fetch('http://127.0.0.1:9333/json')).json()).filter(t => t.type === 'page');
const ev = async (t, expr) => { const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.addEventListener('open', r)); const out = await new Promise(res => { ws.addEventListener('message', e => { const m = JSON.parse(e.data); if (m.id === 1) res(m.result); }); ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } })); }); ws.close(); return out; };
const pm = (await ts()).find(t => t.url.includes('pm.html'));
await ev(pm, `document.querySelector('#add').click()`);
const main = (await ts()).find(t => t.url.includes('index.html'));
await ev(main, `call('login')`);
await new Promise(r => setTimeout(r, 2500));
