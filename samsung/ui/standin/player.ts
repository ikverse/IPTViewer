// A pretend player with a fake clock, for trying the player screen on a PC. It has no
// picture (`standIn: true`), so the player screen draws a coloured stand-in behind its
// controls. "standin://broken" never starts and reports an error, to show the error state.

import type { Player, PlayerEvent, Tracks } from '../services.ts';

export function standInPlayer(): Player {
  let pos = 0, len = 0, playing = false, timer = 0, url = '';
  // made-up tracks: audio 1 Arabic, 2 English; subtitles 1 Arabic, 2 English (null = off)
  const AUDIO = [{ id: 1, label: 'Arabic' }, { id: 2, label: 'English' }];
  const SUBS = [{ id: 1, label: 'Arabic' }, { id: 2, label: 'English' }];
  let audio = 1, subs: number | null = null;
  const fns: { [e: string]: (() => void)[] } = {};
  const fire = (e: PlayerEvent) => (fns[e] || []).forEach(f => f());
  // made-up subtitle lines, one every 3 seconds while subtitles are on
  const subFns: ((t: string, ms: number) => void)[] = [];
  const say = (t: string, ms: number) => subFns.forEach(f => f(t, ms));
  const LINES: { [k: string]: string[] } = {
    English: ['Where were you last night?', 'At the harbour.\nThe boats came in late.', 'Then we wait for morning.'],
    Arabic: ['أين كنت الليلة الماضية؟', 'في الميناء.\nوصلت القوارب متأخرة.', 'إذن ننتظر الصباح.'],
  };
  let lastSub = -1;
  const tick = () => {
    if (!playing) return;
    pos += 0.25;
    if (len && pos >= len) { pos = len; playing = false; fire('time'); fire('ended'); return; }
    fire('time');
    const n = Math.floor(pos / 3);
    if (subs !== null && n !== lastSub) { lastSub = n; const l = LINES[SUBS[subs - 1].label]; say(l[n % l.length], 2500); }
  };
  return {
    standIn: true,
    open(u, start, length) {
      url = u; pos = start; len = length; playing = false;
      clearInterval(timer);
      if (u.indexOf('broken') >= 0) { setTimeout(() => fire('error'), 600); return; }
      fire('buffering');
      setTimeout(() => { if (url !== u) return; playing = true; fire('time'); }, 300);
      timer = window.setInterval(tick, 250);
    },
    play() { if (url.indexOf('broken') < 0) { playing = true; fire('time'); } },
    pause() { playing = false; fire('time'); },
    paused: () => !playing,
    seek(s) { pos = Math.max(0, len ? Math.min(len - 1, s) : s); fire('time'); },
    stop() { playing = false; clearInterval(timer); url = ''; },
    position: () => pos,
    length: () => len,
    tracks: (): Tracks => ({ audio: AUDIO, subs: SUBS, audioOn: audio, subsOn: subs }),
    setAudio(id) { audio = id; },
    setSubs(id) { subs = id; lastSub = -1; if (id === null) say('', 0); },
    why: () => 'The stream could not be reached or the connection was lost. (preparing · PLAYER_ERROR_CONNECTION_FAILED)',
    on(e, f) { (fns[e] = fns[e] || []).push(f); },
    onSubtitle(f) { subFns.push(f); },
  };
}
