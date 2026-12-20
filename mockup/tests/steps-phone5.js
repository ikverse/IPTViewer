module.exports = async ({ open, key, ev, shot, sleep }) => {
  const P = e => ev(`(()=>{const p=window.MOCK.player();return p?JSON.stringify(${e}):'no player'})()`);
  const snack = () => ev('document.querySelector("#psnack").textContent');
  const tap = a => ev(`document.querySelector('[data-act="${a}"]').click()`);
  const skip = () => ev('(document.querySelector(".pskip .cta")||{textContent:"(none)"}).textContent');
  const wide = () => ev('(()=>{const o=[];document.querySelectorAll(".pad *").forEach(e=>{const r=e.getBoundingClientRect();if(r.width&&r.right>window.innerWidth+1)o.push(e.className+":"+e.textContent.slice(0,20))});return o.slice(0,4).join(" | ")||"none"})()');
  await open('phone.html', 412, 915); await sleep(1200); await ev('localStorage.clear()'); await open('phone.html', 412, 915); await sleep(1200);
  await ev('window.MOCK.act("go:series")'); const id = (await ev(`document.querySelector('[data-act^="detail:s"]').dataset.act`)).slice(7);
  await ev(`window.MOCK.act("play:${id}:1:1")`); await sleep(300);
  console.log('buttons:', await ev('[...document.querySelectorAll(".pcontrols .pbtn")].map(b=>b.textContent.trim()).join(" | ")'), '| too wide:', await wide());
  await ev('window.MOCK.player().pos=60'); await tap('pl:mark:intro'); console.log('mark 1:', await snack());
  await ev('window.MOCK.player().pos=150'); await tap('pl:mark:intro'); console.log('mark 2:', await snack());
  await ev('window.MOCK.player().pos=window.MOCK.player().len-90'); await tap('pl:mark:outro'); console.log('outro:', await snack(), '| skip:', await skip()); await shot('w-01-next-episode');
  await tap('pl:skip'); await sleep(300); console.log('next ->', await P('[p.se,p.ep,p.pos]'));
  await ev('window.MOCK.player().pos=58'); await sleep(2300); console.log('skip:', await skip(), '| too wide:', await wide()); await shot('w-02-skip-intro');
  await tap('pl:skip'); await sleep(200); console.log('skipped to', await P('p.pos'), await snack(), '| skip:', await skip());
  await tap('pl:mark:clear'); console.log('clear:', await snack(), '| buttons:', await ev('[...document.querySelectorAll(".pcontrols .pbtn")].map(b=>b.textContent.trim()).join(" | ")'));
};
