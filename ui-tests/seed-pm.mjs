const ts = (await (await fetch('http://127.0.0.1:9333/json')).json()).filter(t => t.type === 'page');
const main = ts.find(t => t.url.includes('index.html'));
const ev = async (t, expr) => { const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.addEventListener('open', r)); const out = await new Promise(res => { ws.addEventListener('message', e => { const m = JSON.parse(e.data); if (m.id === 1) res(m.result); }); ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } })); }); ws.close(); return out; };
await ev(main, `(async()=>{await call('manageLogins');})()`);
await new Promise(r => setTimeout(r, 1500));
const pm = (await (await fetch('http://127.0.0.1:9333/json')).json()).find(t => t.url.includes('pm.html'));
for (let i = 1; i <= 6; i++) await ev(pm, `call('save',{name:'Roblox login number ${i}',username:'some.long.username.${i}@example.com',password:'pw${i}'})`);
await new Promise(r => setTimeout(r, 800));
