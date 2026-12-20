// How smooth the slides are, with the PC's CPU slowed 6 times (a 2021 TV is much slower than a PC).
// Records the time between screen frames during each 300 ms slide; a frame over 20 ms is late.
// Run: node shoot.mjs ./measure-slides.mjs   (prints a table; checks nothing)
export default async ({ send, open, key, ev, sleep }) => {
  const measure = async (label, keyName, n) => {
    await send('Emulation.setCPUThrottlingRate', { rate: 6 });
    await ev(`window.__f = []; (function loop(t){ window.__f.push(t); requestAnimationFrame(loop); })(performance.now()); true`);
    const all = [];
    for (let i = 0; i < n; i++) {
      await sleep(150);
      await ev(`window.__f.length = 0; true`);
      await key(keyName); await sleep(450);
      const f = await ev(`window.__f.slice(0, 60)`);
      let t = 0; for (let j = 1; j < f.length && t < 320; j++) { const x = f[j] - f[j - 1]; all.push(x); t += x; }
    }
    await send('Emulation.setCPUThrottlingRate', { rate: 1 });
    const late = all.filter(x => x > 20).length;
    console.log(label.padEnd(22), `tiles ${String(await ev(`document.querySelectorAll('.tile').length`)).padStart(4)}  frames ${all.length}  on time ${(100 * (all.length - late) / all.length).toFixed(0)}%  longest ${Math.max(...all).toFixed(0)} ms`);
  };
  await open('?start=home');
  await key('ArrowDown', 2); await sleep(500);
  await measure('Home: row right x12', 'ArrowRight', 12);
  await measure('Home: rows down x5', 'ArrowDown', 5);
  await open('?start=movies');
  await measure('Movies: grid down x8', 'ArrowDown', 8);
  await open('?start=live');
  await measure('Live: channels down x10', 'ArrowDown', 10);
};
