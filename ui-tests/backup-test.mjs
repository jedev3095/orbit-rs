import { spawn } from 'node:child_process';
import fs from 'node:fs';
const IDS = process.argv[2].split(','), OUT = process.argv[3];
const results = []; const check = (n, ok, x = '') => { results.push(ok); console.log(`${ok ? 'PASS' : 'FAIL'}  ${n}${ok ? '' : '  -> ' + x}`); };
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function targets() { return (await (await fetch('http://127.0.0.1:9333/json')).json()).filter(t => t.type === 'page'); }
async function evalIn(t, expr) { const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.addEventListener('open', r)); const out = await new Promise(res => { ws.addEventListener('message', e => { const m = JSON.parse(e.data); if (m.id === 1) res(m.result); }); ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } })); }); ws.close(); if (out.exceptionDetails) throw Error(out.exceptionDetails.exception?.description || out.exceptionDetails.text); return out.result.value; }
const main = (await targets()).find(t => t.url.includes('index.html'));
const call = (a, p = {}) => evalIn(main, `call(${JSON.stringify(a)}, ${JSON.stringify(p)}).then(v=>({ok:true,v}),e=>({ok:false,e:e.message}))`);
const type = title => spawn('powershell', ['-NoProfile', '-File', 'typefile.ps1', OUT, title], { stdio: 'inherit' });
fs.rmSync(OUT, { force: true });
check('short backup password refused', (await call('export', { password: 'short' })).ok === false);
type('Save encrypted Orbit backup');
const ex = await call('export', { password: 'a long backup password' });
check('export finished', ex.ok, ex.e);
check('backup file written', fs.existsSync(OUT));
const bytes = fs.readFileSync(OUT);
check('backup has the Orbit header and no plaintext', bytes.subarray(0, 8).toString() === 'ORBIT01\n' && !bytes.includes('fakeone') && !bytes.includes('FAKE'));
check('backup logged', (await call('state')).v.activity.some(a => a.message === 'Encrypted backup saved.'));
check('removing an account works', (await call('remove', { ids: [IDS[1]] })).ok && (await call('state')).v.accounts.length === 1);
type('Import accounts or an Orbit backup');
const bad = await call('import', { password: 'wrong password here!' });
check('wrong backup password refused, nothing imported', bad.ok === false && (await call('state')).v.accounts.length === 1, JSON.stringify(bad));
type('Import accounts or an Orbit backup');
const imp = await call('import', { password: 'a long backup password' });
check('import with the right password adds the account back', imp.ok && imp.v.count === 1 && (await call('state')).v.accounts.length === 2, JSON.stringify(imp));
const pass = results.filter(Boolean).length; console.log(`\n${pass}/${results.length} passed`); process.exit(pass === results.length ? 0 : 1);
