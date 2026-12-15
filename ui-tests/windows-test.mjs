import { execFileSync } from 'node:child_process';
import fs from 'node:fs';

const IDS = process.argv[2].split(',');
const DATA = 'C:\\Users\\user\\AppData\\Local\\Temp\\orbit-ui-test';
const results = [];
const check = (name, ok, extra = '') => { results.push(ok); console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok ? '' : '  -> ' + extra}`); };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ps = (action, match = '') => execFileSync('powershell', ['-NoProfile', '-File', 'winctl.ps1', action, match], { encoding: 'utf8' });
const titles = () => ps('list').split(/\r?\n/).filter(Boolean);

async function targets() { return (await (await fetch('http://127.0.0.1:9333/json')).json()).filter(t => t.type === 'page'); }
async function target(part, wait = 8000) {
  const end = Date.now() + wait;
  while (Date.now() < end) { const t = (await targets()).find(x => x.url.includes(part)); if (t) return t; await sleep(200); }
  return null;
}
async function count(part) { return (await targets()).filter(t => t.url.includes(part)).length; }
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
  if (out.exceptionDetails) throw Error(out.exceptionDetails.exception?.description || out.exceptionDetails.text);
  return out.result.value;
}
const call = (t, a, p = {}) => evalIn(t, `call(${JSON.stringify(a)}, ${JSON.stringify(p)}).then(v=>({ok:true,v}),e=>({ok:false,e:e.message}))`);
const waitFor = async (t, expr, wait = 6000) => { const end = Date.now() + wait; while (Date.now() < end) { try { if (await evalIn(t, expr)) return true; } catch {} await sleep(200); } return false; };
const fill = (t, name, value) => evalIn(t, `(()=>{const i=document.querySelector('#dlg input[name=${name}]');i.value=${JSON.stringify(value)};return true})()`);

const main = await target('index.html');
check('main window up', !!main);

console.log('\n== password manager window ==');
check('open manager', (await call(main, 'manageLogins')).ok);
const pm = await target('pm.html');
check('manager window appears', !!pm);
check('window title set', titles().some(t => t.includes('Local password manager')), titles().join('|'));
check('empty summary shown', await waitFor(pm, `document.querySelector('#summary').textContent.includes('0 Roblox logins')`));
check('fill & sign in hidden outside pick mode', await evalIn(pm, `document.querySelector('#use').hidden`));

await evalIn(pm, `document.querySelector('#add').click()`);
check('add dialog opens', await waitFor(pm, `document.querySelector('#dlg').open`));
await fill(pm, 'name', '<img src=x onerror="window.__xss=1"> main'); await fill(pm, 'username', 'someone'); await fill(pm, 'password', 'hunter2-pass');
await evalIn(pm, `document.querySelector('#dlg button[type=submit]').click()`);
check('login saved and listed', await waitFor(pm, `document.querySelectorAll('#rows tr').length===1`));
check('markup in name rendered as text', await evalIn(pm, `document.querySelector('#rows td').textContent.startsWith('<img') && !window.__xss && !document.querySelector('#rows img')`));
check('main window count updated', (await call(main, 'state')).v.passwords.count === 1);

await evalIn(pm, `document.querySelector('#rows tr').click()`);
await evalIn(pm, `document.querySelector('#edit').click()`);
check('edit dialog prefilled incl. password', await waitFor(pm, `document.querySelector('#dlg input[name=password]')?.value==='hunter2-pass'`));
await fill(pm, 'username', 'someone-else');
await evalIn(pm, `document.querySelector('#dlg button[type=submit]').click()`);
check('edit saved', await waitFor(pm, `document.querySelectorAll('#rows td')[1]?.textContent==='someone-else'`));

check('overlong username rejected', (await call(pm, 'save', { name: 'n', username: 'u'.repeat(600), password: 'p' })).ok === false);
check('empty password rejected', (await call(pm, 'save', { name: 'n', username: 'u', password: '' })).ok === false);
check('unknown id rejected on get', (await call(pm, 'get', { id: '00000000-0000-0000-0000-000000000001' })).ok === false);
check('manager cannot run app commands', (await call(pm, 'rotateApiToken')).ok === false && (await call(pm, 'settings', { apiEnabled: true })).ok === false);
await call(pm, 'save', { name: 'second', username: 'other', password: 'pw2' });
await waitFor(pm, `document.querySelectorAll('#rows tr').length===2`);
await evalIn(pm, `(()=>{const s=document.querySelector('#search');s.value='other';s.dispatchEvent(new Event('input'));})()`);
check('search filters rows', await waitFor(pm, `document.querySelectorAll('#rows tr').length===1`));
await evalIn(pm, `(()=>{const s=document.querySelector('#search');s.value='';s.dispatchEvent(new Event('input'));})()`);
await evalIn(pm, `window.confirm=()=>true; document.querySelector('#rows tr').click(); document.querySelector('#del').click()`);
check('delete removes a login', await waitFor(pm, `document.querySelectorAll('#rows tr').length===1`));
check('logins.dat written (encrypted, no plaintext)', fs.existsSync(`${DATA}\\logins.dat`) && !fs.readFileSync(`${DATA}\\logins.dat`).includes('pw2') && !fs.readFileSync(`${DATA}\\logins.dat`).includes('someone'));
check('second manager request reuses nothing odd (two windows ok)', (await call(main, 'manageLogins')).ok);
await sleep(800);
check('two manager windows can coexist', (await count('pm.html')) === 2);
ps('close', 'Local password manager'); await sleep(1500);
check('manager windows close', (await count('pm.html')) === 0);

console.log('\n== refresh sign-in (pick mode) ==');
check('refreshLogin with no matching login opens picker', (await call(main, 'refreshLogin', { id: IDS[0] })).ok);
const pick = await target('pm.html');
check('picker window opens', !!pick);
check('picker titled for the account', titles().some(t => t.includes('Refresh @fakeone')), titles().join('|'));
check('fill & sign in shown in pick mode', await waitFor(pick, `!document.querySelector('#use').hidden`));
check('picker refuses a login that does not exist', (await call(pick, 'use', { id: '00000000-0000-0000-0000-000000000009' })).ok === false);
check('picker window stays open after the refusal', (await count('pm.html')) === 1);
ps('close', 'Refresh @fakeone'); await sleep(1200);

console.log('\n== add-account browser window ==');
check('open sign-in window', (await call(main, 'login')).ok);
const bar = await target('toolbar.html');
check('toolbar loads', !!bar);
check('sign-in window title', titles().some(t => t.includes('Add account')), titles().join('|'));
check('toolbar shows sign-in guidance', await waitFor(bar, `document.querySelector('#detail').textContent.startsWith('Sign in on Roblox')`));
check('skip/stop hidden outside the queue', await evalIn(bar, `document.querySelector('#skip').hidden && document.querySelector('#stop').hidden`));
await call(main, 'login'); await sleep(800);
check('second login request reuses the window', (await count('toolbar.html')) === 1);
await evalIn(bar, `document.querySelector('#capture').click()`);
check('capture with no session explains itself', await waitFor(bar, `document.querySelector('#detail').textContent.includes('Finish signing in')`));
check('error tone applied', await evalIn(bar, `document.querySelector('#detail').dataset.tone==='error'`));
ps('close', 'Add account'); await sleep(1200);
check('sign-in window closes', await gone('toolbar.html'));

console.log('\n== account browser window (fake session) ==');
check('open account browser', (await call(main, 'browser', { id: IDS[0] })).ok);
const abar = await target('toolbar.html');
check('account toolbar loads', !!abar);
check('account window title', titles().some(t => t.includes('@fakeone')), titles().join('|'));
check('toolbar explains the saved session', await waitFor(abar, `document.querySelector('#detail').textContent.includes('saved session')`));
await call(main, 'browser', { id: IDS[0] }); await sleep(800);
check('second request reuses the account window', (await count('toolbar.html')) === 1);
await sleep(2500);
await evalIn(abar, `document.querySelector('#capture').click()`);
check('fake session is rejected by Roblox, window stays open', await waitFor(abar, `document.querySelector('#detail').textContent.startsWith('Account sign-in failed')`, 15000));
const detail = await evalIn(abar, `document.querySelector('#detail').textContent`);
check('failure text never contains the cookie', !detail.includes('FAKE'), detail);
check('profile folder exists for the account', fs.existsSync(`${DATA}\\Browsers\\${IDS[0].replaceAll('-', '')}`));
ps('close', '@fakeone'); await sleep(2500);
check('account window closes', await gone('toolbar.html'));
const rm = await call(main, 'remove', { ids: [IDS[0]] });
check('remove succeeds', rm.ok, rm.e);
await sleep(500);
check('removing the account deletes its browser profile', !fs.existsSync(`${DATA}\\Browsers\\${IDS[0].replaceAll('-', '')}`));

console.log('\n== Quick Login window ==');
check('open Quick Login', (await call(main, 'loginExternal')).ok);
const quick = await target('quick.html');
check('quick login window appears', !!quick);
const got = await waitFor(quick, `/^[A-Za-z0-9]{4,12}$/.test(document.querySelector('#code').textContent)`, 15000);
check('Roblox issued a code', got, await evalIn(quick, `document.querySelector('#status').textContent`));
check('status explains the approval step', await waitFor(quick, `document.querySelector('#status').textContent.includes('Quick Login')`));
await call(main, 'loginExternal'); await sleep(600);
check('second request reuses the window', (await count('quick.html')) === 1);
await evalIn(quick, `document.querySelector('#close').click()`);
check('close button closes the window', await gone('quick.html'));

const pass = results.filter(Boolean).length;
console.log(`\n${pass}/${results.length} passed`);
process.exit(pass === results.length ? 0 : 1);
