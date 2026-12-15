import http from 'node:http';
import crypto from 'node:crypto';

const PORT = 17963, TOKEN = 'ab'.repeat(32);
const IDS = process.argv[2].split(',');
const results = [];
const check = (name, ok, extra = '') => { results.push(ok); console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok ? '' : '  -> ' + extra}`); };
const sleep = ms => new Promise(r => setTimeout(r, ms));

async function targets() { return (await (await fetch('http://127.0.0.1:9333/json')).json()).filter(t => t.type === 'page'); }
async function target(part, wait = 8000) {
  const end = Date.now() + wait;
  while (Date.now() < end) { const t = (await targets()).find(x => x.url.includes(part)); if (t) return t; await sleep(200); }
  return null;
}
async function gone(part, wait = 6000) {
  const end = Date.now() + wait;
  while (Date.now() < end) { if (!(await targets()).some(x => x.url.includes(part))) return true; await sleep(200); }
  return false;
}
async function evalIn(t, expr) {
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise(r => ws.addEventListener('open', r));
  const out = await new Promise(res => {
    ws.addEventListener('message', e => { const m = JSON.parse(e.data); if (m.id === 1) res(m.result); });
    ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } }));
  });
  ws.close();
  if (out.exceptionDetails) return { error: out.exceptionDetails.exception?.description || out.exceptionDetails.text };
  return { value: out.result.value };
}
const ev = (t, expr) => evalIn(t, expr).then(r => { if (r.error) throw Error(r.error); return r.value; });

function req(method, path, { headers = {}, body, token = TOKEN, host = `127.0.0.1:${PORT}` } = {}) {
  return new Promise((resolve, reject) => {
    const h = { Host: host, ...headers };
    if (token) h.Authorization = `Bearer ${token}`;
    if (body != null) h['Content-Length'] = Buffer.byteLength(body);
    const r = http.request({ host: '127.0.0.1', port: PORT, method, path, headers: h }, res => {
      let data = ''; res.on('data', c => (data += c)); res.on('end', () => resolve({ status: res.statusCode, body: data }));
    });
    r.on('error', reject); if (body != null) r.write(body); r.end();
  });
}

function socket(path, { token = TOKEN, origin } = {}) {
  return new Promise(resolve => {
    const key = crypto.randomBytes(16).toString('base64');
    const h = { Host: `127.0.0.1:${PORT}`, Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': key };
    if (token) h.Authorization = `Bearer ${token}`; if (origin) h.Origin = origin;
    const r = http.request({ host: '127.0.0.1', port: PORT, path, headers: h });
    r.on('upgrade', (res, sock) => {
      const frames = []; let buf = Buffer.alloc(0), closed = false;
      sock.on('data', d => {
        buf = Buffer.concat([buf, d]);
        while (buf.length >= 2) {
          let len = buf[1] & 0x7f, off = 2;
          if (len === 126) { if (buf.length < 4) break; len = buf.readUInt16BE(2); off = 4; }
          if (buf.length < off + len) break;
          const op = buf[0] & 0x0f; const payload = buf.subarray(off, off + len); buf = buf.subarray(off + len);
          if (op === 1) frames.push(payload.toString()); if (op === 8) closed = true;
        }
      });
      sock.on('close', () => (closed = true));
      const send = text => {
        const p = Buffer.from(text), mask = crypto.randomBytes(4);
        const head = p.length < 126 ? Buffer.from([0x81, 0x80 | p.length]) : Buffer.from([0x81, 0x80 | 126, p.length >> 8, p.length & 255]);
        sock.write(Buffer.concat([head, mask, Buffer.from(p.map((b, i) => b ^ mask[i % 4]))]));
      };
      resolve({ status: res.statusCode, frames, send, isClosed: () => closed, end: () => sock.destroy() });
    });
    r.on('response', res => { res.resume(); resolve({ status: res.statusCode }); });
    r.on('error', () => resolve({ status: 0 }));
    r.end();
  });
}

const main = await target('index.html');
check('main window is on the trusted page', !!main);
const call = (t, a, p = {}) => ev(t, `call(${JSON.stringify(a)}, ${JSON.stringify(p)}).then(v=>({ok:true,v}),e=>({ok:false,e:e.message}))`);

console.log('\n== state and bridge ==');
const state = (await call(main, 'state')).v;
check('state lists the 2 seeded accounts', state.accounts.length === 2);
check('state never carries session cookies', !JSON.stringify(state).includes('FAKE') && !JSON.stringify(state).toLowerCase().includes('securitytoken'));
check('state never carries the API token', !JSON.stringify(state).includes(TOKEN));
check('unknown action rejected', (await call(main, 'definitelyNotAnAction')).ok === false);
check('malformed ids rejected', (await call(main, 'stop', { ids: ['nope'] })).ok === false);
check('launch needs multi-instance for 2 accounts', (await call(main, 'launch', { ids: IDS, placeId: 1 })).e?.includes('Multiple Roblox'));
check('launch with bad place rejected', (await call(main, 'launch', { ids: [IDS[0]], placeId: 0 })).ok === false);
check('password-only action from main window is not a command', (await call(main, 'list')).ok === false);

console.log('\n== local API ==');
const s = await call(main, 'settings', { multiInstance: false, launchDelay: 8, hideUsernames: false, rememberWindows: true, closePrevious: false, apiEnabled: true, apiPort: PORT, accent: 'blue' });
check('settings saved and API started', s.ok, s.e);
await sleep(600);
check('API reports running in state', (await call(main, 'state')).v.apiRunning === true);
check('no token -> 401', (await req('GET', '/v1/state', { token: null })).status === 401);
check('wrong token -> 401', (await req('GET', '/v1/state', { token: 'x'.repeat(64) })).status === 401);
check('wrong Host -> 403', (await req('GET', '/v1/state', { host: `localhost:${PORT}` })).status === 403);
check('Origin header -> 403', (await req('GET', '/v1/state', { headers: { Origin: 'https://evil.example' } })).status === 403);
const api = await req('GET', '/v1/state');
check('GET /v1/state -> 200 json', api.status === 200 && JSON.parse(api.body).accounts.length === 2);
check('API state hides cookies and token', !api.body.includes('FAKE') && !api.body.includes(TOKEN));
check('unknown route -> 404', (await req('GET', '/v1/nope')).status === 404);
check('bad JSON -> 400', (await req('POST', '/v1/stop', { body: '{nope' })).status === 400);
check('unknown account id -> 400', (await req('POST', '/v1/stop', { body: JSON.stringify({ ids: [crypto.randomUUID()] }) })).status === 400);
check('invalid launch -> 400', (await req('POST', '/v1/launch', { body: JSON.stringify({ ids: [IDS[0]], placeId: 0 }) })).status === 400);
const big = await req('POST', '/v1/stop', { body: JSON.stringify({ ids: [], pad: 'a'.repeat(70000) }) });
check('oversized body rejected', big.status === 413 || big.status === 400, big.status);
check('GET on a POST route is not allowed', [404, 405].includes((await req('GET', '/v1/launch')).status));
check('/v1/stop for a real, idle account -> 200', (await req('POST', '/v1/stop', { body: JSON.stringify({ ids: [IDS[0]] }) })).status === 200);

console.log('\n== Nexus socket ==');
check('socket without token refused', (await socket(`/Nexus?accountId=${IDS[0]}`, { token: null })).status === 401);
check('socket with browser Origin refused', (await socket(`/Nexus?accountId=${IDS[0]}`, { origin: 'https://evil.example' })).status === 403);
check('socket with bad account refused', (await socket(`/Nexus?accountId=${crypto.randomUUID()}`)).status === 400);
check('socket without accountId refused', (await socket('/Nexus')).status === 400);
const ws = await socket(`/Nexus?accountId=${IDS[0]}`);
check('socket upgrades (101)', ws.status === 101);
ws.send(JSON.stringify({ Name: 'ping' })); await sleep(400);
check('ping answered with pong', ws.frames.includes('pong'), JSON.stringify(ws.frames));
ws.send(JSON.stringify({ Name: 'Log', Payload: { Content: 'hello from nexus' } })); await sleep(500);
let st = (await call(main, 'state')).v;
check('account shows connected', st.accounts.find(a => a.id === IDS[0]).connected === true);
check('Nexus log lands in activity', st.activity.some(a => a.message === 'Nexus: hello from nexus'));
const sent = await call(main, 'nexusSend', { ids: [IDS[0]], message: 'run-this' }); await sleep(400);
check('nexusSend delivers to the client', sent.ok && ws.frames.includes('run-this'), JSON.stringify(sent));
check('nexusSend to an unconnected account fails', (await call(main, 'nexusSend', { ids: [IDS[1]], message: 'x' })).ok === false);
check('empty nexus command rejected', (await call(main, 'nexusSend', { ids: [IDS[0]], message: '' })).ok === false);
const burst = Array.from({ length: 30 }, (_, i) => call(main, 'nexusSend', { ids: [IDS[0]], message: 'm' + i }));
ws.send(JSON.stringify({ Name: 'ping' })); await Promise.all(burst); await sleep(600);
check('30 commands plus a ping all arrive (no send collision)', ws.frames.filter(f => /^m\d+$/.test(f)).length === 30 && ws.frames.filter(f => f === 'pong').length >= 2, ws.frames.length);
ws.send(Buffer.alloc(20000, 97).toString()); await sleep(600);
check('oversized frame closes the socket', ws.isClosed());
const ws2 = await socket(`/Nexus?accountId=${IDS[0]}`);
const rot = await call(main, 'rotateApiToken'); await sleep(500);
check('rotate token ok', rot.ok, rot.e);
check('rotation closes live sockets', ws2.isClosed());
check('old token now rejected', (await req('GET', '/v1/state')).status === 401);
const newToken = ev;
void newToken;
st = (await call(main, 'settings', { multiInstance: false, launchDelay: 8, hideUsernames: false, rememberWindows: true, closePrevious: false, apiEnabled: false, apiPort: PORT, accent: 'blue' }));
await sleep(600);
check('disabling the API stops the listener', await req('GET', '/v1/state').then(() => false, () => true));

const pass = results.filter(Boolean).length;
console.log(`\n${pass}/${results.length} passed`);
process.exit(pass === results.length ? 0 : 1);
