// Live TV, Movies (filters), Series detail, My list, Search.
export default async ({ open, key, hold, type, ev, shot, sleep, check }) => {
  const C = '&clock=Sat 12 Dec · 21:04';
  await open('?start=live' + C);
  await shot('live-01');
  await check('Live starts in the channel list', `document.activeElement.classList.contains('chrow')`);
  await check('numbers in a fixed column', `(() => { const n = [...document.querySelectorAll('.chrow .cname')].map(x => Math.round(x.getBoundingClientRect().left)); return n.length > 2 && new Set(n).size === 1; })()`);
  await key('ArrowRight');
  await check('Right reaches the star', `document.activeElement.classList.contains('favb')`);
  await key('ArrowLeft'); await key('ArrowLeft');
  await check('Left reaches the categories', `document.activeElement.classList.contains('cat')`);
  await key('ArrowDown', 2); await sleep(400);
  await shot('live-02-category');
  await key('ArrowDown', 12); await sleep(200);
  await key('Enter'); await sleep(300);
  await shot('live-03-filter-panel');
  await check('filter panel open', `!!document.querySelector('.ppanel:not([hidden]):not(.closed)')`);
  await key('Escape'); await sleep(300);
  await check('panel closed, focus back on the filter', `document.activeElement.classList.contains('cat')`);

  // the preview's quality buttons: Right past the star onto the picture, Down onto the
  // qualities, OK plays that version
  await open('?start=live' + C);
  await check('preview shows "num · category" and a Default quality', `/^\\d+ · /.test(document.querySelector('.pmeta').textContent) && /Default/.test(document.querySelector('.qbtn.def').textContent)`);
  const chan = await ev(`document.activeElement.querySelector('.cname').textContent`);
  await key('ArrowRight'); await key('ArrowRight'); await sleep(200);
  await check('Right past the star reaches the picture', `document.activeElement.classList.contains('ppic')`);
  await key('ArrowDown'); await sleep(200);
  await check('Down reaches the Default quality', `document.activeElement.classList.contains('qbtn') && document.activeElement.classList.contains('def')`);
  await key('ArrowRight'); await sleep(200);
  const v = await ev(`document.activeElement.dataset.v`);
  await shot('live-04-quality');
  await check('hint names the focused quality', `document.querySelector('#live .hint').textContent === 'OK to watch in ${v} · Back to return'`);
  await check('the shown channel keeps a dim mark in the list', `(() => { const on = document.querySelectorAll('#live .chrow.on'); return on.length === 1 && on[0].querySelector('.cname').textContent === ${JSON.stringify(chan)}; })()`);
  await key('Escape'); await sleep(200);
  await check('Back returns to the same channel row', `document.activeElement.classList.contains('chrow') && document.activeElement.querySelector('.cname').textContent === ${JSON.stringify(chan)}`);
  await check('no row keeps the mark after Back', `!document.querySelector('#live .chrow.on')`);
  await key('ArrowRight'); await key('ArrowRight'); await key('ArrowDown'); await key('ArrowRight'); await sleep(200);
  await key('Enter'); await sleep(900);
  await shot('live-05-quality-playing');
  await check('the player starts with that version', `!document.getElementById('player').hidden && document.querySelector('.ptop .kicker').textContent.trim().endsWith(${JSON.stringify(v)})`);

  await open('?start=movies' + C);
  await shot('movies-01');
  await key('ArrowUp'); await key('Enter'); await sleep(400);
  await shot('movies-02-values-open');
  await check('value row open with focus on All', `document.querySelector('.fvalues').classList.contains('open') && document.activeElement.textContent === 'All'`);
  await key('ArrowRight', 2); await key('Enter'); await sleep(400);
  await shot('movies-03-filtered');
  await check('grid filtered', `/of/.test(document.querySelector('#movies h1 small').textContent) && !document.querySelector('#movies h1 small').textContent.startsWith(document.querySelector('#movies h1 small').textContent.split(' of ')[1])`);
  await key('Escape'); await sleep(300);
  await check('Back closes the value row', `!document.querySelector('.fvalues').classList.contains('open') && document.activeElement.classList.contains('tab')`);
  await key('ArrowDown'); await key('ArrowDown', 3); await sleep(300);
  await shot('movies-04-grid-down');
  await check('grid keeps few tiles in the page', `document.querySelectorAll('#movies .tile').length <= 64`);
  await key('Enter'); await sleep(500);
  await shot('movie-detail');
  await check('detail opened on Play', `/Play|Resume/.test(document.activeElement.textContent)`);
  await key('Escape'); await sleep(300);
  await check('Back returns to the same tile', `document.activeElement.classList.contains('tile')`);

  await open('?start=detail&id=s1' + C);
  await shot('series-detail');
  await key('ArrowRight'); await key('ArrowRight'); await sleep(300);
  await shot('series-detail-episodes');
  await check('episodes reached', `document.activeElement.classList.contains('ep')`);

  await open('?start=mylist' + C);
  await shot('mylist');

  await open('?start=search' + C);
  await shot('search-01-empty');
  await key('Enter'); await key('ArrowDown', 2); await key('ArrowRight', 5); await key('Enter'); await sleep(500);
  await shot('search-02-results');
  await check('results show', `document.querySelectorAll('#search .res').length > 0`);
  await key('ArrowDown', 4); await key('Enter'); await sleep(300);
  await shot('search-03-arabic');
  await check('Arabic keys', `document.querySelector('.key').textContent === 'ا'`);
};
