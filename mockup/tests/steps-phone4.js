module.exports = async ({ open, key, type, ev, shot, sleep }) => {
  const act = a => ev(`window.MOCK.act(${JSON.stringify(a)})`);
  const P = e => ev(`(()=>{const p=window.MOCK.player();return p?JSON.stringify(${e}):'no player'})()`);
  const wide = () => ev('(()=>{const o=[];document.querySelectorAll("#screen *, header *").forEach(e=>{if(e.closest(".tabs,.hrow,.items,.guide,.grow,.gscroll"))return;const r=e.getBoundingClientRect();if(r.width&&r.right>window.innerWidth+1)o.push(e.className+":"+e.textContent.slice(0,20))});return o.slice(0,4).join(" | ")||"none"})()');
  await open('phone.html', 412, 915); await sleep(2500);
  await shot('u-01-home'); console.log('continue:', await ev('[...document.querySelectorAll(".tile.wide .cap:last-child")].map(e=>e.textContent).join(" / ")'));
  await act('go:movies'); await sleep(1200);
  await ev('document.querySelector(\'[data-act="fopen:movies:Genre"]\').click()'); await sleep(100); await shot('u-02-genre-row'); await sleep(300);
  console.log('rows:', await ev('document.querySelectorAll(".filters").length'), '| sheet hidden:', await ev('document.querySelector("#sheet")?document.querySelector("#sheet").hidden:"no sheet el"'), '| values scrollable:', await ev('(()=>{const v=document.querySelector(".values");return v.scrollWidth>v.clientWidth})()'), '| names scrollable:', await ev('(()=>{const v=document.querySelector(".filters");return v.scrollWidth>v.clientWidth})()'), '| too wide:', await wide());
  await ev('document.querySelector(\'[data-act="fset:movies:Genre:Comedy"]\').click()'); await sleep(600); console.log('picked:', await ev('JSON.stringify(window.MOCK.S.filters.movies)'), 'rows:', await ev('document.querySelectorAll(".filters").length')); await shot('u-03-genre-picked');
  await ev('document.querySelector(\'[data-act="fopen:movies:Actor"]\').click()'); await sleep(400); await ev('document.querySelector(\'[data-act="fopen:movies:Actor"]\').click()'); console.log('second press closes:', await ev('document.querySelectorAll(".filters").length'));
  await act('go:live'); await ev('document.querySelector(\'[data-act="fopen:live:Quality"]\').click()'); await sleep(400); await shot('u-04-live-row'); console.log('live rows:', await ev('document.querySelectorAll(".filters").length'));
  await act('go:series'); await sleep(800); const d = await ev(`document.querySelector('[data-act^="detail:s"]').dataset.act`); await act(d); await sleep(1000); await shot('u-05-series-detail');
  console.log('primary:', await ev('document.querySelector(".cta.primary").textContent'), '| thumbs:', await ev('document.querySelectorAll(".ep .thumb").length'), '| too wide:', await wide());
  await ev('document.querySelector(".cta.primary").click()'); await sleep(2300); console.log('player:', await P('[p.se,p.ep,p.pos,p.len]')); await shot('u-06-player');
  await ev('document.querySelector(\'[data-act="pl:next"]\').click()'); const a = +(await P('p.pos')); await key('Escape'); await sleep(300);
  console.log('left at', a, '| primary now:', await ev('document.querySelector(".cta.primary").textContent')); await ev('document.querySelector(".cta.primary").click()'); await sleep(300); console.log('reopened at', await P('p.pos'), '| snack:', await ev('document.querySelector("#psnack").textContent')); await shot('u-07-resumed');
  await key('Escape'); await shot('u-08-detail-after'); await act('go:home'); await sleep(600); await shot('u-09-home-after');
};
