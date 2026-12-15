import { execFileSync, spawn } from 'node:child_process';
const results = []; const check = (n, ok, x = '') => { results.push(ok); console.log(`${ok ? 'PASS' : 'FAIL'}  ${n}${ok ? '' : '  -> ' + x}`); };
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function targets() { return (await (await fetch('http://127.0.0.1:9333/json')).json()).filter(t => t.type === 'page'); }
async function target(part, wait = 8000) { const end = Date.now() + wait; while (Date.now() < end) { const t = (await targets()).find(x => x.url.includes(part)); if (t) return t; await sleep(200); } return null; }
async function evalIn(t, expr) { const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.addEventListener('open', r)); const out = await new Promise(res => { ws.addEventListener('message', e => { const m = JSON.parse(e.data); if (m.id === 1) res(m.result); }); ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } })); }); ws.close(); if (out.exceptionDetails) throw Error(out.exceptionDetails.exception?.description || out.exceptionDetails.text); return out.result.value; }
const call = (t, a, p = {}) => evalIn(t, `call(${JSON.stringify(a)}, ${JSON.stringify(p)}).then(v=>({ok:true,v}),e=>({ok:false,e:e.message}))`);
const waitFor = async (t, expr, wait = 8000) => { const end = Date.now() + wait; while (Date.now() < end) { try { if (await evalIn(t, expr)) return true; } catch {} await sleep(200); } return false; };
const main = await target('index.html');
await call(main, 'manageLogins');
const pm = await target('pm.html');
const typer = spawn('powershell', ['-NoProfile', '-File', 'typefile.ps1', process.argv[2], 'password-manager CSV'], { stdio: 'inherit' });
evalIn(pm, `document.querySelector('#csv').click()`).catch(() => {});
const review = await target('review.html', 20000);
check('review window opens after picking the CSV', !!review);
if (review) {
  check('4 records reviewed', await waitFor(review, `document.querySelectorAll('#rows tr').length===4`));
  const rows = await evalIn(review, `[...document.querySelectorAll('#rows tr')].map(r=>({box:r.querySelector('input')?.checked, text:r.textContent}))`);
  check('Roblox login pre-ticked', rows[0].box === true, JSON.stringify(rows[0]));
  check('unrecognised website left unticked with reason', rows[1].box === false && rows[1].text.includes('Website not recognized'), JSON.stringify(rows[1]));
  check('missing website left unticked with reason', rows[2].box === false && rows[2].text.includes('No website'), JSON.stringify(rows[2]));
  check('repeat of the first row flagged as duplicate and not tickable', rows[3].box === undefined && rows[3].text.includes('Exact duplicate'), JSON.stringify(rows[3]));
  check('passwords are never shown', !(await evalIn(review, `document.body.textContent`)).includes('pw-one'));
  await evalIn(review, `document.querySelectorAll('#rows tr')[1].querySelector('input').click()`);
  await evalIn(review, `document.querySelector('#go').click()`);
  const closed = await (async () => { const end = Date.now() + 6000; while (Date.now() < end) { if (!(await targets()).some(t => t.url.includes('review.html'))) return true; await sleep(200); } return false; })();
  check('review window closes on import', closed);
  await sleep(800);
  const list = await call(pm, 'list');
  const names = list.v.entries.map(e => e.username).sort();
  check('ticked rows were imported', names.includes('csvuser1') && names.includes('csvuser2'), names.join(','));
  check('unticked row was not imported', !names.includes('csvuser3'));
  check('exact duplicate imported only once', names.filter(n => n === 'csvuser1').length === 1, names.join(','));
}
const pass = results.filter(Boolean).length; console.log(`\n${pass}/${results.length} passed`); process.exit(pass === results.length ? 0 : 1);
