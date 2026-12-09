'use strict';
(() => {
  const $ = (id) => document.getElementById(id);
  const input = $('url'), result = $('result'), form = $('form'), cleanBtn = $('clean');
  let resolveEnabled = false;

  function el(tag, props, ...kids) {
    const n = document.createElement(tag);
    if (props) for (const [k, v] of Object.entries(props)) {
      if (k === 'text') n.textContent = v; else if (k === 'class') n.className = v; else n.setAttribute(k, v);
    }
    for (const k of kids) if (k) n.append(k);
    return n;
  }

  async function api(path, body) {
    let res;
    try {
      res = await fetch(path, body === undefined ? undefined : {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
      });
    } catch { throw new Error('Network error, please try again.'); }
    let data = null;
    try { data = await res.json(); } catch { /* non-JSON body */ }
    if (!res.ok) {
      if (res.status === 429) throw new Error('Too many requests, try again in a minute.');
      throw new Error((data && data.error) || `Request failed (HTTP ${res.status}).`);
    }
    return data;
  }

  function showError(msg) {
    result.replaceChildren(el('div', { class: 'card' }, el('p', { class: 'error', text: msg })));
  }

  function describe(step) {
    const a = step.action || {};
    if (a.type === 'unwrap') return `Unwrapped ${step.rule}`;
    if (a.type === 'strip_params') return `Removed parameters (${step.rule}): ${(a.params || []).join(', ')}`;
    return `Removed tracking (${step.rule})`;
  }

  function copyButton(text) {
    const b = el('button', { type: 'button', class: 'secondary', text: 'Copy' });
    b.addEventListener('click', async () => {
      try { await navigator.clipboard.writeText(text); b.textContent = 'Copied'; }
      catch { b.textContent = 'Copy failed'; }
      setTimeout(() => { b.textContent = 'Copy'; }, 1800);
    });
    return b;
  }

  function render(cleaned, original, hops) {
    const card = el('div', { class: 'card' });
    const link = el('a', { class: 'url', href: cleaned.url, target: '_blank', rel: 'noopener noreferrer nofollow', text: cleaned.url });
    card.append(link, el('div', { class: 'actions' }, copyButton(cleaned.url)));
    if (!cleaned.changed && !cleaned.redirect_required && !(hops && hops.length > 1)) card.append(el('p', { class: 'note', text: 'No tracking found in this link.' }));

    if (cleaned.redirect_required) {
      const warn = el('div', { class: 'warn' }, el('p', { text: 'This tracker hides the destination. It can only be revealed by following the redirect, which tells the sender the link was clicked.' }));
      if (resolveEnabled && !hops) {
        const b = el('button', { type: 'button', text: 'Follow redirect (server-side)' });
        b.addEventListener('click', () => run('/api/v1/resolve', original, b));
        warn.append(b);
      }
      card.append(warn);
    }

    const steps = cleaned.steps || [];
    if (steps.length || (hops && hops.length)) {
      const d = el('details', null, el('summary', { text: 'What was removed' }));
      if (hops && hops.length) {
        d.append(el('p', { text: 'Redirect hops:' }), el('ol', null, ...hops.map((h) => el('li', { text: h }))));
      }
      if (steps.length) d.append(el('ul', null, ...steps.map((s) => el('li', { text: describe(s) }))));
      card.append(d);
    }
    result.replaceChildren(card);
  }

  async function run(path, url, btn) {
    const b = btn || cleanBtn;
    b.disabled = true;
    try {
      const data = await api(path, { url });
      if (path.endsWith('/resolve')) render(data.result, url, data.hops || []);
      else render(data, url, null);
    } catch (e) { showError(e.message); }
    finally { b.disabled = false; }
  }

  function submit() {
    const url = input.value.trim();
    if (!url) { showError('Please paste a link first.'); input.focus(); return; }
    run('/api/v1/clean', url);
  }

  form.addEventListener('submit', (e) => { e.preventDefault(); submit(); });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); submit(); }
  });

  async function init() {
    try {
      const v = await api('/api/v1/version');
      resolveEnabled = v.resolve_enabled === true;
      if (v.version) $('version').textContent = `v${v.version}`;
    } catch { /* footer keeps placeholder */ }
    const q = new URLSearchParams(location.search).get('url');
    if (q) { input.value = q; submit(); }
  }
  init();
})();
