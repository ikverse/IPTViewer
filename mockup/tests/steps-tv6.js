module.exports = async ({ open, key, type, ev, shot, sleep }) => {
  const foc = () => ev('document.activeElement && (document.activeElement.dataset.act || document.activeElement.id || document.activeElement.tagName)');
  const toast = () => ev('document.querySelector("#toast").textContent');
  const scr = () => ev('window.MOCK.S.screen');
  await open('index.html', 1920, 1080); await sleep(800); await ev('localStorage.clear()'); await open('index.html', 1920, 1080); await sleep(2000);
  // my list
  await key('ArrowRight', 2); console.log('focus:', await foc()); await key('Enter'); console.log('toast:', await toast(), '| button:', await ev('document.activeElement.textContent'), '| home row:', await ev('[...document.querySelectorAll(".row h2")].map(h=>h.textContent).slice(0,3).join(" / ")'));
  // profile menu by keys
  await key('ArrowUp'); await key('ArrowRight', 8); console.log('top right focus:', await foc()); await key('Enter'); await sleep(200); console.log('menu focus:', await foc(), '| items:', await ev('[...document.querySelectorAll("#pmenu .popt")].map(b=>b.textContent).join(" / ")')); await shot('x-01-profile-menu');
  await key('Escape'); console.log('esc closes menu:', await ev('!document.querySelector("#pmenu")'), await foc()); await key('Enter'); await key('Enter'); await sleep(1200); console.log('screen:', await scr()); await shot('x-02-my-list');
  // settings
  await ev('window.MOCK.act("go:settings")'); await sleep(300); await shot('x-03-settings'); console.log('settings focus:', await foc());
  await key('ArrowRight'); console.log('right ->', await foc()); await key('ArrowDown', 3); console.log('panel end ->', await foc()); await key('ArrowLeft'); console.log('left ->', await foc()); await shot('x-03b-settings-list');
  await key('ArrowDown'); console.log('focus:', await foc()); await key('Enter', 2); console.log('autoskip on:', await ev('document.querySelector(".switch").classList.contains("on")'), '| focus kept:', await foc()); await shot('x-03c-settings-playback');
  await key('Escape'); console.log('esc ->', await foc(), await scr()); await key('ArrowDown'); await key('ArrowRight'); console.log('focus:', await foc()); await key('Enter'); console.log('confirm text:', await ev('document.activeElement.querySelector(".rside").textContent')); await key('Enter'); console.log('toast:', await toast(), '| continue left:', await ev('Object.keys(JSON.parse(localStorage.getItem("iptviewer-mock-positions"))).join(",")'));
  await key('ArrowLeft'); await key('ArrowDown'); await shot('x-03d-settings-shortcuts'); await key('ArrowDown', 12); console.log('bottom focus:', await foc(), '| visible:', await ev('(()=>{const r=document.activeElement.getBoundingClientRect();return r.bottom<=innerHeight})()')); await shot('x-04-settings-bottom');
  console.log('overflow settings:', await ev('[...document.querySelectorAll(".srow,.scat,.skeylist div,.spanel,.settings h1")].filter(e=>e.scrollWidth>e.clientWidth+1).map(e=>e.textContent.slice(0,30)).join("|")||"none"'));
  // offline bar
  await ev('window.MOCK.act("offline")'); await ev('window.MOCK.act("go:movies")'); await sleep(800); await shot('x-05-offline'); await ev('window.MOCK.act("offline")');
  // stream error
  await ev('window.MOCK.act("demoerror")'); await sleep(200); await shot('x-06-stream-error'); console.log('error focus:', await foc()); await key('ArrowRight'); console.log('->', await foc()); await key('Enter'); console.log('toast:', await toast(), '| error gone:', await ev('!window.MOCK.player().error'), '| quality:', await ev('window.MOCK.player().quality'));
  // favourite in live player
  await ev('window.MOCK.act("pl:fav")'); console.log('fav toast:', await toast()); await shot('x-07-live-player-fav'); await ev('window.MOCK.act("pl:fav")'); await key('Escape');
  // favourite stars in live list
  await ev('window.MOCK.act("go:live")'); await sleep(300); await key('ArrowRight'); console.log('right of row ->', await foc()); await key('ArrowDown'); console.log('down ->', await foc()); await key('Enter'); console.log('toast:', await toast(), '| focus after:', await foc(), '| favourites now:', await ev('window.MOCK.stations.filter(s=>s.fav).length')); await shot('x-08-live-stars');
  await key('ArrowLeft'); console.log('left ->', await foc());
  // sign out -> login
  await ev('window.MOCK.act("signout")'); await sleep(300); console.log('screen:', await scr(), '| topbar hidden:', await ev('getComputedStyle(document.querySelector("#topbar")).display'), '| focus:', await foc());
  await type('http://my.tv:8080'); await key('Backspace'); await key('0'); console.log('typed:', await ev('document.querySelector("#lg-url").value')); await key('Enter'); console.log('enter ->', await foc()); await key('ArrowDown', 3); console.log('down x3 ->', await foc()); await key('Enter'); console.log('error:', await ev('document.querySelector("#lg-err").textContent'), '| focus:', await foc());
  await type('me'); await key('ArrowDown'); await type('secret'); await shot('x-09-sign-in'); await key('ArrowRight'); console.log('right of password ->', await foc()); await key('Enter'); console.log('password shown as:', await ev('document.querySelector("#lg-pass").type')); await key('Enter');
  await key('ArrowDown'); console.log('->', await foc()); await key('Enter'); await sleep(900); console.log('screen:', await scr()); await shot('x-10-sync'); await key('Escape'); console.log('esc ignored:', await scr());
  await sleep(6500); console.log('after sync:', await scr(), '| topbar:', await ev('getComputedStyle(document.querySelector("#topbar")).display'), '| focus:', await foc());
  await ev('window.MOCK.act("go:expired")'); await sleep(200); await shot('x-11-expired'); console.log('expired focus:', await foc());
  await ev('window.MOCK.go("home",null,false)'); await key('ArrowDown', 2); console.log('home rows ok, focus:', await foc());
};
