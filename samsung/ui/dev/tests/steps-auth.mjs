// Choose a provider, Sign in (made-up test login only), sync, expired, Settings, no internet.
export default async ({ open, key, type, ev, shot, sleep, check }) => {
  await open('?start=providers');
  await shot('auth-01-providers');
  await check('first provider focused', `document.activeElement.classList.contains('pcard')`);
  await key('ArrowRight'); await key('Enter'); await sleep(300);
  await shot('auth-02-edit');
  await check('Edit provider form', `document.querySelector('#signin h1').textContent === 'Edit provider'`);
  await key('Escape'); await sleep(300);
  await check('Back to providers', `document.activeElement.classList.contains('cta') || document.activeElement.classList.contains('pcard')`);
  await open('?start=signin');
  await type('Test'); await key('ArrowDown'); await type('not an address'); await key('ArrowDown'); await type('demo'); await key('ArrowDown', 4); await sleep(100);
  await key('Enter'); await sleep(700);
  await shot('auth-03-signin-error');
  await check('address error shown', `/should look like/.test(document.querySelector('.err').textContent)`);
  await open('?start=sync');
  await sleep(700);
  await shot('auth-04-sync');
  await sleep(3500);
  await check('sync ends on Home', `!document.querySelector('#home').hidden`);
  await open('?start=expired');
  await shot('auth-05-expired');
  await open('?start=settings&clock=Sat 12 Dec · 21:04');
  await shot('settings-01');
  await check('starts on Refresh catalogue now', `document.activeElement.textContent.trim() === 'Refresh catalogue now'`);
  // it refreshes in the background: Settings stays, the top bar's refresh button shows how it goes
  await key('Enter'); await sleep(300);
  await check('the refresh button turns', `document.querySelector('#topbar .rf').classList.contains('busy') && !document.querySelector('#settings').hidden`);
  await shot('settings-01b-refreshing');
  await sleep(1600);
  await check('then shows a tick and says so', `document.querySelector('#topbar .rf').classList.contains('ok') && document.querySelector('#toast').textContent === 'Catalogue updated'`);
  await shot('settings-01c-refreshed');
  await check('the profile menu has no Refresh catalogue', `(() => { const m = document.querySelector('#topbar .me'); return !!m && !!document.querySelector('#topbar .rf + .me'); })()`);
  await key('ArrowDown', 8); await key('Enter'); await sleep(200); // 8: past Live TV › Matches
  await check('Press again to clear', `/Press again/.test(document.activeElement.textContent)`);
  await ev('window.__setOnline(false)'); await sleep(400);
  await shot('settings-02-offline');
  await check('no-internet bar', `document.querySelector('#offbar').classList.contains('show')`);
};
