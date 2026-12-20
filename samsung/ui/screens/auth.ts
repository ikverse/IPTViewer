// The screens without the top menu: Choose a provider, Sign in and Edit provider (the same
// form; on Edit an empty password keeps the saved one), the first sync with its progress,
// and Account expired. The login is typed by the user on the TV's own keyboard, straight
// into the fields; the screens pass it on to the brain and never keep, show or log it.

import { h, txt, empty } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { FreeZone } from '../focus/zones.ts';
import { confirm, toast } from '../components/overlays.ts';
import { brain } from '../services.ts';
import type { Provider, SyncStep } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

const logo = () => h('div.logo.big', null, [h('span', { style: { fontWeight: '800' } }, 'IPT'), h('b', null, 'V'), h('span', null, 'iewer')]);
const STORE_NOTE = 'Logins stay on this TV, in its own storage.';

// ------------------------------------------------------------------ Choose a provider
export function providersScreen(): Screen {
  const layer = new Layer('providers');
  const list = h('div');
  const addB = h('button.cta.f', { tabindex: -1 }, 'Add provider');
  bind(addB, { ok: () => app.go('signin', { back: true }) });
  const box = h('div.authbox.widebox', null, [logo(), h('h1', null, 'Choose a provider'), h('div.meta', null, 'Each provider keeps its own lists, history, My list and favourites.'), list, h('div', { style: { marginTop: '18px' } }, addB), h('div.from', null, STORE_NOTE)]);
  const el = h('div.screen', { id: 'providers' }, h('div.auth', null, box));
  const zone = layer.add(new FreeZone(box, { first: () => list.querySelector('.pcard') as HTMLElement }));

  // Each drawing has a number: one that finishes after a newer one started is thrown away, so
  // an older list (say "Checking…") never replaces a newer one ("Signed out"). A thrown-away
  // drawing that was to put the focus on the first card leaves that to the newest one.
  let drawNo = 0, focusFirstWanted = false;
  async function draw(focusFirst: boolean): Promise<boolean> {
    const mine = ++drawNo;
    if (focusFirst) focusFirstWanted = true;
    const ps = await brain().providers();
    if (mine !== drawNo) return false;
    focusFirst = focusFirstWanted;
    focusFirstWanted = false;
    empty(list);
    ps.forEach((p: Provider) => {
      const card = h('div.pcard.f', { tabindex: -1 }, [txt('h2', p.name), h('div.pstatus', null, [h('i.' + p.state), p.status]), p.synced ? h('div.psync', null, p.synced) : null]);
      bind(card, { ok: () => openProvider(p) });
      const edit = h('button.cta.f', { tabindex: -1 }, 'Edit');
      bind(edit, { ok: () => app.go('signin', { edit: p, back: true }) });
      const rm = h('button.cta.f', { tabindex: -1 }, 'Remove');
      bind(rm, { ok: () => confirm('Remove this provider?', p.name, 'Remove', () => brain().removeProvider(p.id).then(() => { toast('Provider removed'); draw(true); })) });
      list.appendChild(h('div.prow', null, [card, edit, rm]));
    });
    if (!ps.length) { app.go('signin', {}); return true; }
    if (focusFirst) { zone.last = null; engine.focus(layer, zone, null, null); }
    return true;
  }

  // a status line arrived (an account check answered): redraw, keeping the focus
  let shown = false;
  brain().onProvidersChanged(() => {
    if (!shown) return;
    const at = Array.prototype.indexOf.call(list.querySelectorAll('.f'), zone.last);
    draw(false).then(drawn => {
      if (!drawn) return;
      const again = list.querySelectorAll('.f')[at] as HTMLElement | undefined;
      if (again) zone.last = again;
      // only when nothing (a question, a menu) is open over the list
      if (engine.layers[engine.layers.length - 1] === layer && layer.active === zone) engine.restore(layer);
    });
  });

  return {
    name: 'providers', el, layer, bare: true,
    show() { shown = true; draw(true); },
    leave() { shown = false; },
  };
}

/** Choose a provider: its Home (the first time: the sync; no password here yet: Sign in). */
function openProvider(p: Provider): Promise<void> {
  return brain().chooseProvider(p.id).then(() => { app.setProvider(p.name); app.go('home', undefined, true); });
}

// ------------------------------------------------------------------ Sign in / Edit provider
function field(label: string, type: string, placeholder = ''): { el: HTMLElement; input: HTMLInputElement } {
  const input = h('input.f', { type, placeholder, autocomplete: 'off', autocapitalize: 'off', spellcheck: 'false' }) as HTMLInputElement;
  return { el: h('label.field', null, [h('span', null, label), input]), input };
}

export function signinScreen(): Screen {
  const layer = new Layer('signin');
  const title = h('h1');
  const name = field('Name', 'text', 'Home');
  const url = field('Provider address', 'text', 'http://provider.example:8080');
  const user = field('Username', 'text');
  const pass = field('Password', 'password');
  const showB = h('button.cta.small.f', { tabindex: -1 }, 'Show');
  const err = h('div.err');
  const goB = h('button.cta.primary.f', { tabindex: -1 });
  const backB = h('button.cta.f', { tabindex: -1 }, 'Back');
  // the first start (no provider, no IPTViewer account): the providers can come from the account
  const accountB = h('button.cta.f', { tabindex: -1 }, 'Sign in to your IPTViewer account');
  const box = h('div.authbox', null, [logo(), title, h('div.meta', null, 'Use the address, username and password your IPTV provider gave you.'), name.el, url.el, user.el, h('div.pwrow', null, [pass.el, showB]), err, h('div.btns', null, [goB, backB, accountB]), h('div.from', null, 'Your login stays on this TV, in its own storage.')]);
  const el = h('div.screen', { id: 'signin' }, h('div.auth', null, box));
  // a provider from the account: only its password is typed, so the cursor starts there
  let toPassword = false;
  const zone = layer.add(new FreeZone(box, { first: () => (toPassword ? pass.input : name.input), remember: false }));
  let editing: Provider | null = null;
  /** signing in again to a saved provider (no password on this TV yet): it opens after */
  let again = false;
  let busy = false;

  // OK in a field: the TV opens its keyboard there; on the PC the field is typed into directly
  [name, url, user, pass].forEach(f => bind(f.input, { ok: () => zone.move('down') || engine.jump(layer, 'down') }));
  bind(showB, { ok: () => { const shown = pass.input.type === 'text'; pass.input.type = shown ? 'password' : 'text'; showB.textContent = shown ? 'Show' : 'Hide'; } });
  bind(backB, { ok: () => app.back() });
  bind(accountB, { ok: () => app.go('account') });
  bind(goB, { ok: submit });

  async function submit() {
    if (busy) return;
    busy = true;
    err.textContent = '';
    goB.textContent = 'Checking…';
    const r = await brain().saveProvider({ id: editing ? editing.id : undefined, name: name.input.value.trim(), address: url.input.value.trim(), username: user.input.value.trim(), password: pass.input.value });
    busy = false;
    goB.textContent = editing && !again ? 'Save' : 'Sign in';
    if (!r.ok) { err.textContent = r.error || 'That did not work.'; return; }
    pass.input.value = '';
    if (editing && again) await openProvider(editing);
    else if (editing) { toast('Provider saved'); app.go('providers', undefined, true); }
    else { app.setProvider(name.input.value.trim() || 'My provider'); app.go('sync', {}); }
  }

  return {
    name: 'signin', el, layer, bare: true,
    show(arg: { edit?: Provider; back?: boolean; again?: boolean } = {}, back: boolean) {
      if (back) { engine.restore(layer); return; }
      editing = arg.edit || null;
      again = !!arg.again && !!editing;
      toPassword = again && !!editing && !!editing.username;
      title.textContent = editing && !again ? 'Edit provider' : 'Sign in to your provider';
      goB.textContent = editing && !again ? 'Save' : 'Sign in';
      backB.hidden = !arg.back;
      accountB.hidden = true;
      if (!editing && !arg.back) brain().accountEmail().then(e => { accountB.hidden = !!e; });
      name.input.value = editing ? editing.name : '';
      url.input.value = editing ? editing.address : '';
      user.input.value = editing ? editing.username : '';
      pass.input.value = '';
      pass.input.type = 'password'; showB.textContent = 'Show';
      pass.input.placeholder = editing && !again ? 'Leave empty to keep the saved password' : '';
      err.textContent = '';
      engine.focus(layer, zone, null, null);
    },
    leave() { pass.input.value = ''; },
  };
}

// ------------------------------------------------------------------ the IPTViewer account
// (not in the mockup, 2026-12-19): the account's email and password, typed on the TV's
// keyboard; the password goes to the account service once and is never kept or shown.
export function accountScreen(): Screen {
  const layer = new Layer('account');
  const email = field('Email', 'email');
  const pass = field('Password', 'password');
  const showB = h('button.cta.small.f', { tabindex: -1 }, 'Show');
  const msg = h('div.err');
  const goB = h('button.cta.primary.f', { tabindex: -1 }, 'Sign in');
  const createB = h('button.cta.f', { tabindex: -1 }, 'Create account');
  const backB = h('button.cta.f', { tabindex: -1 }, 'Back');
  const forgotB = h('button.cta.small.f', { tabindex: -1 }, 'Forgot password?');
  const box = h('div.authbox', null, [
    logo(), h('h1', null, 'IPTViewer account'), h('div.meta', null, 'Sync My list, watch history, skip marks and settings across your devices.'),
    email.el, h('div.pwrow', null, [pass.el, showB]), msg, h('div.btns', null, [goB, createB, backB]), h('div', { style: { marginTop: '14px' } }, forgotB),
    h('div.from', null, 'Your IPTV provider’s password is never synced: it stays on each device.'),
  ]);
  const el = h('div.screen', { id: 'account' }, h('div.auth', null, box));
  const zone = layer.add(new FreeZone(box, { first: () => (email.input.value ? pass.input : email.input), remember: false }));
  let busy = false;

  const say = (text: string, ok: boolean) => { msg.textContent = text; msg.style.color = ok ? 'var(--muted)' : ''; };
  [email, pass].forEach(f => bind(f.input, { ok: () => zone.move('down') || engine.jump(layer, 'down') }));
  bind(showB, { ok: () => { const shown = pass.input.type === 'text'; pass.input.type = shown ? 'password' : 'text'; showB.textContent = shown ? 'Show' : 'Hide'; } });
  bind(backB, { ok: () => app.back() });
  bind(goB, { ok: () => submit(false) });
  bind(createB, { ok: () => submit(true) });
  bind(forgotB, { ok: forgot });

  async function submit(create: boolean) {
    if (busy) return;
    busy = true;
    say('', false);
    goB.textContent = 'Please wait…';
    const password = pass.input.value;
    pass.input.value = '';
    const r = await brain().accountSignIn(email.input.value, password, create);
    busy = false;
    goB.textContent = 'Sign in';
    if (!r.ok) { say(r.error || 'That did not work.', false); engine.focus(layer, zone, null, null); return; }
    toast('Signed in. Your lists will sync.');
    app.back();
  }

  async function forgot() {
    if (busy) return;
    const r = await brain().accountForgot(email.input.value);
    say(r.message, r.ok);
  }

  return {
    name: 'account', el, layer, bare: true,
    show(_arg: unknown, back: boolean) {
      if (back) { engine.restore(layer); return; }
      pass.input.value = '';
      pass.input.type = 'password'; showB.textContent = 'Show';
      say('', false);
      busy = false;
      goB.textContent = 'Sign in';
      engine.focus(layer, zone, null, null);
    },
    leave() { pass.input.value = ''; },
  };
}

// ------------------------------------------------------------------ first sync
/** "Downloading · 4.2 MB" (one decimal); under 100 KB just "Downloading". No percentages: the
 *  provider does not say how large a list is. */
function downloading(bytes: number): string {
  return bytes < 100 * 1024 ? 'Downloading' : `Downloading · ${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function syncScreen(): Screen {
  const layer = new Layer('sync');
  const rows = h('div');
  const note = h('div.meta', null, 'This takes a minute the first time. After that it happens by itself each day.');
  const box = h('div.authbox', null, [logo(), h('h1', null, 'Getting your catalogue'), note, rows]);
  const el = h('div.screen', { id: 'sync' }, h('div.auth', null, box));
  layer.onBack = () => true; // the sync runs to its end

  function draw(steps: SyncStep[]) {
    empty(rows);
    steps.forEach(s => {
      const done = s.total ? s.done >= s.total : s.done > 0;
      const pct = s.total ? Math.min(100, s.done / s.total * 100) : (s.done ? 100 : 0);
      const count = done || !(s.waiting || s.bytes !== undefined) ? (s.total ? `${s.done} / ${s.total}` : '')
        : s.waiting ? 'Waiting' : downloading(s.bytes || 0);
      rows.appendChild(h('div.syncrow' + (done ? '.done' : ''), null, [h('span.slabel', null, s.label), h('span.scount', null, count), h('span.bar', null, h('b', { style: { width: pct + '%' } }))]));
    });
  }

  return {
    name: 'sync', el, layer, bare: true,
    async show() {
      draw([]);
      const end = await brain().sync(draw);
      if (end === 'expired') app.go('expired');
      else if (end === 'failed') { toast('The provider did not answer'); app.go('providers', undefined, true); }
      else { app.changed(); app.go('home', undefined, true); }
    },
  };
}

// ------------------------------------------------------------------ account expired
export function expiredScreen(): Screen {
  const layer = new Layer('expired');
  const meta = h('div.meta');
  const again = h('button.cta.primary.f', { tabindex: -1 }, 'Try again');
  const other = h('button.cta.f', { tabindex: -1 }, 'Sign in with another account');
  bind(again, { ok: () => app.go('sync', {}) });
  bind(other, { ok: () => app.go('providers', undefined, true) });
  const box = h('div.authbox', null, [logo(), h('h1', null, 'Your account has expired'), meta, h('div.btns', null, [again, other])]);
  const el = h('div.screen', { id: 'expired' }, h('div.auth', null, box));
  const zone = layer.add(new FreeZone(box, { first: () => again }));
  return {
    name: 'expired', el, layer, bare: true,
    async show() {
      meta.textContent = await brain().expiredText();
      engine.focus(layer, zone, null, null);
    },
  };
}
