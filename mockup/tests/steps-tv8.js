module.exports = async ({ open, key, type, ev, shot, sleep }) => {
  const foc = () => ev('document.activeElement && (document.activeElement.dataset.act || document.activeElement.id || document.activeElement.tagName)');
  await open('index.html', 1920, 1080); await sleep(1500);
  await ev('window.MOCK.act("signout")'); await sleep(300); console.log('toast after sign out:', JSON.stringify(await ev('document.querySelector("#toast").classList.contains("show")')));
  await key('ArrowDown', 2); await type('secret'); await key('ArrowRight'); console.log('right at end of password ->', await foc()); await key('Enter'); console.log('type:', await ev('document.querySelector("#lg-pass").type'), '| button:', await ev('document.activeElement.textContent')); await key('ArrowLeft'); console.log('left ->', await foc());
  await key('ArrowLeft'); console.log('left inside text stays:', await foc(), await ev('document.querySelector("#lg-pass").selectionStart'));
  await ev('window.MOCK.go("movies",null,false)'); await ev('window.MOCK.act("offline")'); await sleep(900); await shot('x-05-offline');
};
