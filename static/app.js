// Homestock client glue (~100 lines). HTMX does the rest.

// Steppers: <div data-stepper data-min="1"><button data-step="-1"> <input> <button data-step="1">
document.addEventListener('click', e => {
  const b = e.target.closest('[data-step]'); if (!b) return;
  const wrap = b.closest('[data-stepper]'), input = wrap.querySelector('input');
  const min = +(wrap.dataset.min ?? 0), max = wrap.dataset.max ? +wrap.dataset.max : Infinity;
  input.value = Math.min(max, Math.max(min, (+input.value || 0) + +b.dataset.step));
  input.dispatchEvent(new Event('change', { bubbles: true }));
});

function clearSheet() { document.getElementById('sheet').innerHTML = ''; history.replaceState(null, '', location.pathname + location.search.replace(/[?&]item=\d+/, '')); }
function closeSheet() {
  if (history.state?.homestockSheet) { history.back(); return; }
  clearSheet();
}
document.addEventListener('click', e => {
  document.querySelectorAll('details[data-account-menu][open]').forEach(menu => {
    if (!menu.contains(e.target)) menu.open = false;
  });
});
window.addEventListener('popstate', clearSheet);
document.addEventListener('click', e => {
  if (e.target.closest('[data-sheet-history]')) history.pushState({ ...history.state, homestockSheet: true }, '');
});
document.addEventListener('keydown', e => {
  if (e.key === 'Escape') {
    document.querySelectorAll('details[data-account-menu][open]').forEach(menu => menu.open = false);
    closeSheet();
  }
  if (e.key === '/' && !/INPUT|TEXTAREA|SELECT/.test(e.target.tagName)) { e.preventDefault(); location.href = '/search'; }
});
document.addEventListener('click', e => {
  const button = e.target.closest('[data-view-choice]');
  if (!button) return;
  const switcher = button.closest('[data-view-switcher]');
  if (!switcher) return;
  switcher.dataset.viewMode = button.dataset.viewChoice;
  switcher.querySelectorAll('[data-view-choice]').forEach(choice => {
    choice.setAttribute('aria-pressed', String(choice === button));
  });
});
document.addEventListener('change', e => {
  const input = e.target.closest('[data-photo-preview-input]');
  if (!input?.files?.[0]) return;
  const previews = (input.dataset.previewTargets ?? input.dataset.previewTarget ?? '')
    .split(/\s+/)
    .map(id => document.getElementById(id))
    .filter(Boolean);
  if (!previews.length) return;
  if (input.dataset.objectUrl) URL.revokeObjectURL(input.dataset.objectUrl);
  input.dataset.objectUrl = URL.createObjectURL(input.files[0]);
  previews.forEach(preview => {
    preview.src = input.dataset.objectUrl;
    preview.hidden = false;
  });
});
document.addEventListener('htmx:afterRequest', e => {
  if (!e.target.matches('#qa-form') || !e.detail.ctx?.response?.ok) return;
  qaReset(e.target);
  const contents = document.getElementById('contents');
  if (!contents) return;
  const locId = contents.dataset.currentLoc;
  const formUrl = new URL(e.target.action, location.href);
  const scope = formUrl.searchParams.get('scope');
  const url = `/loc/${locId}/contents${scope ? `?scope=${encodeURIComponent(scope)}` : ''}`;
  htmx.ajax('GET', url, { target: '#contents', swap: 'innerHTML' });
});

// Toasts: show a flash left by a failed form post, and clear any toast after a few seconds.
function showToast(message) {
  const t = Object.assign(document.createElement('div'), { className: 'toast toast-error', textContent: message });
  t.setAttribute('role', 'alert');
  document.getElementById('toast')?.replaceChildren(t);
}
let toastTimer;
function watchToasts() {
  const box = document.getElementById('toast'); if (!box) return;
  new MutationObserver(() => {
    clearTimeout(toastTimer);
    if (box.childElementCount) toastTimer = setTimeout(() => box.replaceChildren(), 4000);
  }).observe(box, { childList: true });
  const flash = document.cookie.split('; ').find(c => c.startsWith('hs_flash='));
  if (flash) {
    document.cookie = 'hs_flash=; Path=/; Max-Age=0; SameSite=Lax';
    try { showToast(decodeURIComponent(flash.slice('hs_flash='.length))); } catch {}
  }
}
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watchToasts); else watchToasts();

// Theme
function htmlTheme() { return document.documentElement.dataset.theme; }
function flipTheme() { document.documentElement.dataset.theme = htmlTheme() === 'dark' ? 'light' : 'dark'; }

// Drag & drop (pointer devices ≥640px). Sources: [data-drag-loc], [data-drag-item]. Targets: [data-drop-loc].
let drag = null;
const canDrag = () => matchMedia('(min-width: 640px) and (pointer: fine)').matches;
document.addEventListener('dragstart', e => {
  if (!canDrag()) { e.preventDefault(); return; }
  const s = e.target.closest('[data-drag-loc],[data-drag-item]'); if (!s) return;
  drag = s.dataset.dragLoc ? { kind: 'loc', id: s.dataset.dragLoc } : { kind: 'item', id: s.dataset.dragItem };
  e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', drag.kind + ':' + drag.id);
  s.classList.add('opacity-40');
});
document.addEventListener('dragend', e => { document.querySelectorAll('.opacity-40,.drop-ok').forEach(n => n.classList.remove('opacity-40', 'drop-ok')); drag = null; });
document.addEventListener('dragover', e => {
  const t = e.target.closest('[data-drop-loc]'); if (!t || !drag) return;
  if (drag.kind === 'loc' && t.dataset.dropLoc === drag.id) return;   // server also rejects descendants
  if (drag.kind === 'item' && t.dataset.dropLoc === 'root') return;
  e.preventDefault(); t.classList.add('drop-ok');
});
document.addEventListener('dragleave', e => { const t = e.target.closest('[data-drop-loc]'); if (t) t.classList.remove('drop-ok'); });
document.addEventListener('drop', e => {
  const t = e.target.closest('[data-drop-loc]'); if (!t || !drag) return; e.preventDefault();
  const current = document.getElementById('contents')?.dataset.currentLoc;
  const scope = new URLSearchParams(location.search).get('scope');   // absent → server uses the saved preference
  const url = drag.kind === 'loc' ? `/loc/${drag.id}/move` : `/items/${drag.id}/move`;
  const values = drag.kind === 'loc' ? { parent: t.dataset.dropLoc } : { location_id: t.dataset.dropLoc };
  if (current) values.current = current;
  if (scope) values.scope = scope;
  htmx.ajax('POST', url, { values, target: '#contents', swap: 'innerHTML' }).then(() => htmx.trigger(document.body, 'tree-changed'));
});

// Share shopping list: Web Share → fallback sheet (Email + Copy)
async function shareList() {
  const text = await (await fetch('/shopping/share.txt')).text();
  if (navigator.share) {
    try { await navigator.share({ title: 'Shopping list', text }); return; }
    catch (err) { if (err.name === 'AbortError') return; }
  }
  htmx.ajax('GET', '/shopping/share-sheet', { target: '#sheet' });
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text); }
  catch { const ta = Object.assign(document.createElement('textarea'), { value: text }); document.body.append(ta); ta.select(); document.execCommand('copy'); ta.remove(); }
}
