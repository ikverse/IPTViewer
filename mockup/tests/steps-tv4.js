module.exports = async ({ open, key, type, ev, shot, sleep }) => {
  const P = e => ev(`(()=>{const p=window.MOCK.player();return p?JSON.stringify(${e}):'no player'})()`);
  const foc = () => ev('document.activeElement && (document.activeElement.dataset.act || document.activeElement.tagName)');
  await open('index.html', 1920, 1080); await sleep(2500);
  await shot('s-01-home');
  // 1. filter row
  await ev('window.MOCK.act("go:movies")'); await sleep(1500);
  await key('ArrowRight', 2); await key('Enter'); await sleep(120); await shot('s-02-genre-row-opening'); await sleep(400);
  console.log('row open, focus:', await foc(), '| rows:', await ev('document.querySelectorAll(".library .filters").length'), '| side panel:', await ev('!!document.querySelector("#fpanel")'));
  await key('ArrowRight', 14); console.log('after 14 rights focus:', await foc(), '| values scrollLeft:', await ev('document.querySelector(".values").scrollLeft'), '| focused visible:', await ev('(()=>{const r=document.activeElement.getBoundingClientRect(),v=document.querySelector(".values").getBoundingClientRect();return r.left>=v.left-1&&r.right<=v.right+1})()'));
  await shot('s-03-genre-row-scrolled');
  await key('ArrowUp'); console.log('up from values ->', await foc());
  await key('ArrowDown'); console.log('down again ->', await foc());
  await key('ArrowLeft', 12); await key('Enter'); await sleep(600); console.log('picked:', await ev('JSON.stringify(window.MOCK.S.filters.movies)'), '| focus:', await foc(), '| rows:', await ev('document.querySelectorAll(".library .filters").length'));
  await shot('s-04-genre-picked');
  await key('ArrowRight', 3); await key('Enter'); await sleep(400); await key('ArrowRight', 2); await shot('s-05-actor-row');
  await key('Escape'); console.log('esc closes row:', await ev('document.querySelectorAll(".library .filters").length'), 'focus:', await foc(), 'screen:', await ev('window.MOCK.S.screen'));
  await key('ArrowDown'); console.log('down to grid ->', await foc());
  // live keeps its panel
  await ev('window.MOCK.act("go:live")'); await ev('window.MOCK.act("fopen:live:Quality")'); console.log('live side panel:', await ev('!!document.querySelector("#fpanel")')); await key('Escape');
  // 3+4. series detail thumbs, resume
  await ev('window.MOCK.act("go:home")'); await key('ArrowDown'); console.log('continue tile:', await foc()); await shot('s-06-continue');
  const sid = await ev('window.MOCK.act("go:series"), document.querySelector(".grid .tile").dataset.act');
  await key('ArrowDown'); await key('Enter'); await sleep(1200); console.log('detail primary:', await ev('document.querySelector(".cta.primary").textContent')); await shot('s-07-series-detail');
  await key('Enter'); await sleep(300); console.log('player:', await P('[p.se,p.ep,p.pos,p.len,p.ui]'), 'toast:', await ev('document.querySelector("#toast").textContent'), 'focus:', await foc());
  await shot('s-08-player-resume');
  // 5. shortcuts
  await sleep(5400); console.log('after 5s ui:', await P('p.ui'), 'focus:', await foc()); await shot('s-09-player-hidden');
  const p0 = +(await P('p.pos')); await key('ArrowRight', 3); console.log('3x right: +', (+(await P('p.pos'))) - p0);
  await key('ArrowLeft'); await key('ArrowUp', 2); console.log('vol:', await P('p.vol')); await key('m'); console.log('muted:', await P('p.muted'));
  await key(' '); console.log('space paused:', await P('p.paused'), 'ui:', await P('p.ui')); await key('k'); console.log('k paused:', await P('p.paused'));
  await key('5'); console.log('5 ->', await P('Math.round(p.pos/p.len*100)'));
  await key('n'); await sleep(200); console.log('n ->', await P('[p.se,p.ep,p.pos]'));
  await key('?'); await sleep(200); await shot('s-10-shortcuts'); console.log('keys panel focus:', await foc()); await key('Escape'); console.log('after esc panel:', await P('p.panel'), await foc());
  await key('s'); console.log('s panel:', await P('p.panel')); await key('ArrowDown'); await key('Enter'); console.log('audio:', await P('p.audio')); await key('Escape');
  await sleep(5300); await key('Enter'); console.log('enter shows ui:', await P('p.ui'), 'focus:', await foc());
  await key('ArrowRight'); console.log('arrow moves focus:', await foc());
  await key(' '); console.log('space on focused button, paused:', await P('p.paused'));
  // 2. back button
  await ev('document.querySelector("#player .pback").click()'); console.log('back button closes player:', await ev('!window.MOCK.player()'), 'screen:', await ev('window.MOCK.S.screen'), 'focus:', await foc());
  console.log('detail now:', await ev('document.querySelector(".cta.primary").textContent'), '| ep states:', await ev('[...document.querySelectorAll(".ep .epstate")].slice(5,10).map(e=>e.textContent).join(" / ")'), '| thumbs with bar:', await ev('document.querySelectorAll(".ep .thumb .bar").length'));
  await shot('s-11-detail-after');
  // resume = saved - 5
  const saved = await ev('(()=>{const W=JSON.parse(localStorage.getItem("iptviewer-mock-positions"));const l=Object.keys(W).filter(k=>k.startsWith("last:"));return JSON.stringify(l.length)})()'); console.log('series with history:', saved);
  await key('Enter'); await sleep(200); const a = +(await P('p.pos')); await sleep(3200); await key('Escape'); const st = await ev('(()=>{const W=JSON.parse(localStorage.getItem("iptviewer-mock-positions"));const b=document.querySelector(".cta.primary").dataset.act.slice(5);return W[b][0]})()');
  await key('Enter'); await sleep(200); console.log('started', a, '| saved on leaving', st, '| reopened at', await P('p.pos'), '(expect saved-5 or +1)'); await key('Backspace'); console.log('backspace closes:', await ev('!window.MOCK.player()'));
  // reload keeps it
  await open('index.html', 1920, 1080); await sleep(1500); await key('ArrowDown'); console.log('after reload continue first:', await ev('document.querySelector(".tile.wide .cap.name").textContent+" · "+document.querySelector(".tile.wide .cap:last-child").textContent'));
  // movie + live
  await ev('window.MOCK.act("play:"+window.MOCK.S.constructor&&"")').catch(()=>{});
  await ev('window.MOCK.act(document.querySelectorAll(".tile.wide")[2].dataset.act)'); await sleep(300); console.log('movie player:', await P('[p.pos,p.len]')); await shot('s-12-movie-player'); await key('Escape');
  await ev('window.MOCK.act("play:"+window.MOCK.stations[0].id)'); await sleep(5400); const c0 = await P('p.it.name'); await key('ArrowRight'); console.log('live right:', c0, '->', await P('p.it.name')); await key(' '); await key('c'); console.log('c panel:', await P('p.panel')); await key('Escape'); await key('g'); console.log('g ->', await ev('window.MOCK.S.screen'), 'player closed:', await ev('!window.MOCK.player()'));
  console.log('overflow:', JSON.stringify(await ev(`(()=>{const o=[];for(const s of ['home','live','guide','movies','series','search']){window.MOCK.go(s,null,false);document.querySelectorAll('#stage h1,#stage h2,#stage .cta,#stage .navb,#stage .tab,#stage .cat,#stage .key,#stage .pbtn').forEach(e=>{if(e.scrollWidth>e.clientWidth+1)o.push(s+':'+e.className+':'+e.textContent.slice(0,30))})}return o})()`)));
};
