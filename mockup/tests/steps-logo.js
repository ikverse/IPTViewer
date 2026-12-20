module.exports = async ({ open, ev, shot, sleep }) => {
  await open('index.html', 1920, 1080); await sleep(2000); await shot('logo-big-screen');
  console.log('tv logo:', await ev('document.querySelector(".logo").textContent'), '| title:', await ev('document.title'));
  await open('phone.html', 412, 915); await sleep(2000); await shot('logo-phone');
  console.log('phone logo:', await ev('document.querySelector(".logo").textContent'), '| title:', await ev('document.title'));
};
