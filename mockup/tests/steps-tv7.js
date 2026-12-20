module.exports = async ({ open, key, type, ev, shot, sleep }) => {
  const foc = () => ev('document.activeElement && (document.activeElement.dataset.act || document.activeElement.id || document.activeElement.tagName)');
  const scr = () => ev('window.MOCK.S.screen');
  await open('index.html', 1920, 1080); await sleep(1500);
  await ev('window.MOCK.act("signout")'); await sleep(300); console.log('screen:', await scr(), '| focus:', await foc());
  await type('myprovider'); await key('Enter'); await type('me'); await key('ArrowDown'); await type('secret'); console.log('fields:', await ev('[document.querySelector("#lg-url").value,document.querySelector("#lg-user").value,document.querySelector("#lg-pass").value.length].join(" | ")'));
  await key('ArrowDown'); console.log('down from password ->', await foc()); await key('Enter'); console.log('password field type:', await ev('document.querySelector("#lg-pass").type'), '| button:', await ev('document.activeElement.textContent')); await key('Enter');
  await key('ArrowDown'); console.log('->', await foc()); await key('Enter'); console.log('bad address:', await ev('document.querySelector("#lg-err").textContent'), '| focus:', await foc());
  await ev('document.querySelector("#lg-url").value="http://my.provider.example:8080"'); await shot('x-09-sign-in');
  await ev('window.MOCK.act("signin")'); await sleep(900); console.log('screen:', await scr()); await shot('x-10-sync'); await key('Escape'); console.log('esc ignored:', await scr());
  await sleep(6500); console.log('after sync:', await scr(), '| topbar:', await ev('getComputedStyle(document.querySelector("#topbar")).display'), '| focus:', await foc());
  await ev('window.MOCK.act("signout")'); await ev('document.querySelector("#lg-url").value="http://a.b";document.querySelector("#lg-user").value="expired";document.querySelector("#lg-pass").value="x"'); await ev('window.MOCK.act("signin")'); await sleep(200); console.log('expired user ->', await scr()); await shot('x-11-expired'); await key('ArrowRight'); console.log('->', await foc());
};
