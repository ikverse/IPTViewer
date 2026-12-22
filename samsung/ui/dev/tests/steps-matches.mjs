// Live TV › Matches and Settings › Matches (as the PC, 2026-12-18; not in the mockup).
export default async ({ open, key, shot, sleep, check }) => {
  const C = '&clock=Fri 18 Dec · 21:04';
  await open('?start=live' + C);
  await check('Matches is pinned first with its live count', `(() => { const c = document.querySelector('#live .cat'); return c.querySelector('.name').textContent === 'Matches' && c.textContent.includes('2 live') && !!c.querySelector('.mdot'); })()`);
  await check('Live still opens on the channel list', `document.activeElement.classList.contains('chrow')`);
  await key('ArrowLeft'); await key('ArrowLeft'); await key('ArrowUp'); await sleep(400);
  await check('Matches shows its cards in place of the list', `getComputedStyle(document.querySelector('#live .mpane')).display !== 'none' && document.querySelectorAll('#live .mcard').length === 7`);
  await key('ArrowRight'); await sleep(200);
  await check('Right reaches the filters', `document.activeElement.classList.contains('mfilt')`);
  await key('ArrowDown'); await sleep(200);
  await check('Down reaches the first card', `!!document.activeElement.closest('.mcard')`);
  await shot('matches-01');
  await key('ArrowDown'); await sleep(200);
  await check('a card with two channels has a button each', `document.activeElement.classList.contains('mch')`);
  await shot('matches-02-channel-button');
  await key('ArrowUp', 2); await key('ArrowRight', 3); await key('Enter'); await sleep(400);
  await check('a filter keeps only its competition', `[...document.querySelectorAll('#live .mcomp')].every(x => x.textContent === document.querySelector('#live .mfilt.on').textContent)`);
  await shot('matches-03-filter');
  await open('?start=settings' + C);
  await key('ArrowDown', 3); await key('ArrowRight'); await sleep(200);
  await check('Settings has Live TV › Matches with its line', `[...document.querySelectorAll('.srow.two')].some(r => r.textContent.includes('Football matches on beIN, in Live TV') && !!r.querySelector('.switch.on'))`);
  await shot('matches-04-settings');
};
