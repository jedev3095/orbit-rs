'use strict';
const $ = s => document.querySelector(s);
const pending = new Map();
let seq = 0;
const bridge = window.__bridge;
const page = document.body.dataset.page;
const MAX_WAIT = 900000;

function h(tag, props = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) el.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat()) el.append(kid instanceof Node ? kid : document.createTextNode(String(kid ?? '')));
  return el;
}

function call(action, payload = {}) {
  if (!bridge) return Promise.reject(Error('Open Orbit.exe to use this window.'));
  const id = String(++seq);
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(id); reject(Error('The operation timed out.')); }, MAX_WAIT);
    pending.set(id, { resolve, reject, timer });
    bridge.postMessage({ id, action, payload });
  });
}

const listeners = [];
bridge?.addEventListener('message', e => {
  const m = e.data;
  if (m.type === 'result') {
    const p = pending.get(m.id);
    if (!p) return;
    clearTimeout(p.timer); pending.delete(m.id);
    m.ok ? p.resolve(m.data) : p.reject(Error(m.error));
    return;
  }
  for (const f of listeners) f(m);
});

function toast(text) {
  const t = $('#toast');
  if (!t) return;
  t.textContent = text; t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { t.hidden = true; }, 4500);
}
const fail = e => toast(e.message || String(e));

function ask(title, fields, label, handler) {
  const d = $('#dlg');
  const inputs = fields.map(f => h('label', { class: 'tfield' }, f.label, h('input', { type: f.type || 'text', value: f.value ?? '', name: f.name, autocomplete: 'off', maxlength: f.max })));
  const err = h('p', { class: 'dlg-error', role: 'alert' });
  const submit = h('button', { class: 'primary', type: 'submit' }, label);
  const form = h('form', { method: 'dialog' }, h('h2', {}, title), inputs, err, h('div', { class: 'trow end' }, h('button', { type: 'button', onclick: () => d.close() }, 'Cancel'), submit));
  form.addEventListener('submit', async ev => {
    ev.preventDefault();
    const values = Object.fromEntries(inputs.map(l => [l.querySelector('input').name, l.querySelector('input').value]));
    submit.disabled = true;
    try { await handler(values); d.close(); } catch (e) { err.textContent = e.message; } finally { submit.disabled = false; }
  });
  d.replaceChildren(form);
  d.showModal();
  inputs[0]?.querySelector('input').focus();
}

function pm() {
  let rows = [], selected = '', pick = false;
  const body = $('#rows'), search = $('#search'), summary = $('#summary');
  function draw() {
    const q = search.value.toLowerCase();
    body.replaceChildren(...rows.filter(r => (r.name + ' ' + r.username).toLowerCase().includes(q)).map(r => {
      const tr = h('tr', { class: r.id === selected ? 'sel' : '', tabindex: 0 }, h('td', {}, r.name), h('td', {}, r.username), h('td', {}, r.website), h('td', {}, r.added));
      tr.addEventListener('click', () => { selected = r.id; draw(); });
      tr.addEventListener('dblclick', () => (pick ? use() : edit()));
      return tr;
    }));
  }
  async function load() {
    const data = await call('list');
    rows = data.entries; pick = data.pick; summary.textContent = data.summary;
    if (data.match && !selected) selected = data.match;
    $('#use').hidden = !pick;
    draw();
  }
  const guard = f => async () => { try { await f(); } catch (e) { fail(e); } };
  const need = () => { if (!selected) throw Error('Select a saved login first.'); return selected; };
  async function use() { await call('use', { id: need() }); }
  async function edit() {
    const id = need();
    const cur = await call('get', { id });
    ask('Edit Roblox login', [{ label: 'Name', name: 'name', value: cur.name, max: 200 }, { label: 'Username or email', name: 'username', value: cur.username, max: 512 }, { label: 'Password', name: 'password', type: 'password', value: cur.password, max: 4096 }], 'Save encrypted', async v => { await call('save', { id, ...v }); await load(); });
  }
  $('#add').onclick = guard(async () => ask('Add Roblox login', [{ label: 'Name', name: 'name', value: 'Roblox', max: 200 }, { label: 'Username or email', name: 'username', max: 512 }, { label: 'Password', name: 'password', type: 'password', max: 4096 }], 'Save encrypted', async v => { await call('save', v); await load(); }));
  $('#edit').onclick = guard(edit);
  $('#del').onclick = guard(async () => { const id = need(); if (confirm('Remove this saved password? Its Roblox session and historical encrypted backups will remain.')) { await call('delete', { id }); selected = ''; await load(); } });
  $('#csv').onclick = guard(async () => { const r = await call('importCsv'); if (r) toast(`Imported ${r.added} logins. Original CSV is still plaintext.`); await load(); });
  $('#export').onclick = guard(async () => ask('Encrypt password export', [{ label: 'Export password (at least 12 characters)', name: 'password', type: 'password' }, { label: 'Confirm password', name: 'confirm', type: 'password' }], 'Continue', async v => {
    if (v.password.length < 12 || v.password !== v.confirm) throw Error('Use at least 12 characters and matching passwords.');
    await call('export', { password: v.password });
  }));
  $('#restore').onclick = guard(async () => ask('Unlock password export', [{ label: 'Export password', name: 'password', type: 'password' }], 'Choose file', async v => { const r = await call('restore', { password: v.password }); if (r) toast(`Restored ${r.added} logins.`); await load(); }));
  $('#recover').onclick = guard(async () => { if (confirm('Restore the previous encrypted local password vault? The current file will be preserved.')) { await call('recover'); await load(); } });
  $('#use').onclick = guard(use);
  search.oninput = draw;
  listeners.push(m => { if (m.type === 'changed') load().catch(fail); });
  load().catch(fail);
}

function review() {
  const body = $('#rows');
  let rows = [];
  const sync = () => { $('#go').disabled = !rows.some(r => r.box?.checked) && !review.accounts; };
  call('init').then(data => {
    $('#title').textContent = data.title; $('#intro').textContent = data.intro; review.accounts = data.accounts;
    rows = data.rows.map(r => {
      const box = r.canSelect ? h('input', { type: 'checkbox', checked: r.selected }) : null;
      box?.addEventListener('change', sync);
      body.append(h('tr', {}, h('td', {}, box ?? ''), h('td', {}, r.number), h('td', {}, r.name), h('td', {}, r.username), h('td', {}, r.website), h('td', {}, r.status)));
      return { number: r.number, box };
    });
    sync();
  }).catch(fail);
  $('#go').onclick = () => call('done', { selected: rows.filter(r => r.box?.checked).map(r => r.number) }).catch(fail);
  $('#cancel').onclick = () => call('cancel').catch(fail);
}

function quick() {
  listeners.push(m => {
    if (m.type === 'code') $('#code').textContent = m.code;
    if (m.type === 'status') $('#status').textContent = m.text;
  });
  $('#copy').onclick = () => call('copy').catch(fail);
  $('#open').onclick = () => call('open').catch(fail);
  $('#close').onclick = () => call('close').catch(fail);
  call('ready').catch(fail);
}

function toolbar() {
  const address = $('#address');
  let tabState = null;
  const failNavigation = e => { $('#detail').textContent = $('#detail').title = e.message; $('#detail').dataset.tone = 'error'; };
  const send = (action, payload = {}) => call(action, payload).catch(failNavigation);
  const btn = (id, action) => { $(id).onclick = () => send(action); };
  btn('#back', 'back'); btn('#forward', 'forward'); btn('#reload', 'reload'); btn('#saved', 'saved'); btn('#capture', 'capture'); btn('#skip', 'skip'); btn('#stop', 'stop'); btn('#new-tab', 'newTab');
  $('#navigation').onsubmit = e => { e.preventDefault(); const url = address.value; address.blur(); send('navigate', { url }); };
  const renderTabs = m => {
    const state = JSON.stringify([m.tabs, m.activeTab, m.canTabs]);
    if (state === tabState) return;
    tabState = state;
    const strip = $('#tabs');
    const focused = document.activeElement?.dataset.tabId;
    strip.replaceChildren(...m.tabs.map(tab => {
      const label = tab.title || (tab.url === 'about:blank' ? 'New tab' : tab.url) || 'New tab';
      const select = h('button', { class: 'tab-title', role: 'tab', 'aria-selected': String(tab.id === m.activeTab), 'data-tab-id': tab.id, title: label, onclick: () => send('selectTab', { tabId: tab.id }) }, label);
      const close = h('button', { class: 'tab-close', 'aria-label': `Close ${label}`, title: 'Close tab', onclick: () => send('closeTab', { tabId: tab.id }) }, '×');
      close.hidden = !m.canTabs;
      return h('div', { class: `browser-tab${tab.id === m.activeTab ? ' active' : ''}` }, select, close);
    }));
    if (focused) strip.querySelector(`[data-tab-id="${Number(focused)}"]`)?.focus();
    $('#new-tab').disabled = !m.canTabs;
  };
  listeners.push(m => {
    if (m.type !== 'toolbar') return;
    if (m.tabs) renderTabs(m);
    if (m.url != null && document.activeElement !== address) address.value = m.url === 'about:blank' ? '' : m.url;
    if (m.focusAddress) { address.value = m.url === 'about:blank' ? '' : (m.url || ''); address.focus(); address.select(); }
    if (m.status != null) $('#status').textContent = m.status;
    if (m.detail != null) $('#detail').textContent = $('#detail').title = m.detail;
    if (m.tone != null) $('#detail').dataset.tone = m.tone;
    if (m.capture != null) $('#capture').disabled = !m.capture;
    if (m.saved != null) $('#saved').disabled = !m.saved;
    if (m.queued != null) for (const id of ['#skip', '#stop']) $(id).hidden = !m.queued;
  });
  call('ready').catch(failNavigation);
}

({ pm, review, quick, toolbar })[page]?.();
