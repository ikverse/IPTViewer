module.exports = async ({ open, key, ev, shot, sleep }) => {
  const P = e => ev(`(()=>{const p=window.MOCK.player();return p?JSON.stringify(${e}):'no player'})()`);
  const toast = () => ev('document.querySelector("#toast").textContent');
  const btns = () => ev('[...document.querySelectorAll("#player .pcontrols .pbtn")].map(b=>b.textContent.trim()).join(" | ")');
  const skip = () => ev('(document.querySelector("#player .pskip .pbtn")||{textContent:"(none)"}).textContent');
  await open('index.html', 1920, 1080); await sleep(1500);
  await ev('localStorage.clear()'); await open('index.html', 1920, 1080); await sleep(1500);
  await ev('window.MOCK.act("go:series")'); const d = await ev(`document.querySelector('[data-act^="detail:s"]').dataset.act`); const id = d.slice(7);
  await ev(`window.MOCK.act("play:${id}:1:1")`); await sleep(300);
  console.log('buttons:', await btns(), '| row too wide:', await ev('(()=>{const c=document.querySelector("#player .pcontrols");return c.scrollWidth>c.clientWidth+1||c.offsetHeight>70})()'));
  await key('i'); console.log('I with no marks:', await toast());
  await ev('window.MOCK.player().pos=60'); await ev('window.MOCK.act("pl:mark:intro")'); console.log('mark 1:', await toast(), '| buttons:', await btns());
  await ev('window.MOCK.act("pl:mark:intro")'); console.log('same spot:', await toast());
  await ev('window.MOCK.player().pos=150'); await ev('window.MOCK.act("pl:mark:intro")'); console.log('mark 2:', await toast(), '| buttons:', await btns());
  await ev('window.MOCK.player().pos=window.MOCK.player().len-90'); await ev('window.MOCK.act("pl:mark:outro")'); console.log('outro:', await toast(), '| skip shows:', await skip());
  await shot('v-01-outro-offer');
  await key('o'); await sleep(300); console.log('O ->', await P('[p.se,p.ep,p.pos]'), '| skip:', await skip());
  await ev('window.MOCK.act("pl:seek:58")'); await sleep(2300); console.log('at', await P('p.pos'), 'skip:', await skip()); await shot('v-02-skip-intro');
  await sleep(4500); console.log('ui hidden:', await P('!p.ui'), '| skip still visible:', await ev('getComputedStyle(document.querySelector("#player .pskip")).opacity')); await shot('v-03-skip-hidden-ui');
  await key('Enter'); await sleep(200); console.log('Enter ->', await P('p.pos'), await toast(), '| skip:', await skip());
  await ev('window.MOCK.act("pl:seek:-80")'); await sleep(1200); await key('i'); console.log('I ->', await P('p.pos'));
  await key('Enter'); await sleep(100); await ev('window.MOCK.act("pl:seek:-60")'); await sleep(300); await ev('document.querySelector("#player .pskip .pbtn").click()'); console.log('click skip ->', await P('p.pos'));
  // last episode
  const n = await ev(`window.MOCK.act("back"), 0`); await ev(`(()=>{const it=window.MOCK.S; })()`);
  const last = await ev(`(()=>{window.MOCK.act("play:${id}:1:10");const p=window.MOCK.player();p.pos=p.len-30;return p.it.seasons.join()})()`); await sleep(1300); console.log('seasons', last, '| last ep skip label:', await skip()); await key('o'); await sleep(1500); console.log('O on last ->', await P('[p.ep,p.len-p.pos,p.paused]'));
  await ev('window.MOCK.act("pl:mark:clear")'); console.log('clear:', await toast(), '| buttons:', await btns(), '| skip:', await skip()); await key('Escape');
  // movie
  await ev('window.MOCK.act("go:movies")'); const m = await ev(`document.querySelector('[data-act^="detail:m"]').dataset.act.slice(7)`); await ev(`window.MOCK.act("play:${m}")`); await sleep(200); console.log('movie buttons:', await btns());
  await ev('window.MOCK.player().pos=window.MOCK.player().len-200'); await ev('window.MOCK.act("pl:mark:outro")'); console.log('movie outro:', await toast(), '| skip:', await skip()); await key('?'); await sleep(200); await shot('v-04-shortcuts'); await key('Escape'); await key('Escape');
  await open('index.html', 1920, 1080); await sleep(1200); console.log('marks kept after reload:', await ev('Object.keys(JSON.parse(localStorage.getItem("iptviewer-mock-positions"))).filter(k=>k.startsWith("marks:")).join()'));
};
