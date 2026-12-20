// The screens on a wider screen (run with SHOOT_SIZE, e.g. 2580x1080 for 21:9): the stage widens
// as the PC app does, so rows, grids and the match cards fill the width.
export default async ({ open, key, shot, sleep, check }) => {
  const C = '&clock=Fri 18 Dec · 21:04';
  const w = 'document.getElementById(\'stage\').offsetWidth';
  await open('?start=home' + C);
  await check('the stage fills the window width', `${w} === innerWidth || innerWidth / innerHeight <= 16 / 9 + 0.01`);
  await shot('wide-01-home');
  await open('?start=movies' + C);
  await shot('wide-02-movies');
  await open('?start=live' + C);
  await check('the preview sits at the right edge', `Math.round(document.querySelector('#live .preview').getBoundingClientRect().right) === Math.round(innerWidth - 80 * innerWidth / ${w})`);
  await shot('wide-03-live');
  await key('ArrowLeft'); await key('ArrowLeft'); await key('ArrowUp'); await sleep(400);
  await shot('wide-04-matches');
  await open('?start=search' + C);
  await shot('wide-05-search');
  await open('?start=settings' + C);
  await shot('wide-06-settings');
};
