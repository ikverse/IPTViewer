// The remote's buttons as the screens see them, named as in samsung/contract/platform.d.ts.
// One addition: 'hold' is OK held down, which the platform sends as `ok` with `hold: true`.
// On the PC the keyboard stands in:
//   arrows, Enter = OK (held for half a second = holding OK), Escape or Backspace = Back,
//   Space = Play/Pause, S = Stop, comma / full stop = Rewind / Fast-forward,
//   Page Up / Page Down = CH+ / CH−, 0-9 = number keys.

export type Dir = 'up' | 'down' | 'left' | 'right';
export type Key = Dir | 'ok' | 'hold' | 'back' | 'playPause' | 'play' | 'pause' | 'stop' | 'rewind' | 'fastForward' | 'channelUp' | 'channelDown'
  | 'next' | 'previous'
  | '0' | '1' | '2' | '3' | '4' | '5' | '6' | '7' | '8' | '9';

export interface KeySource {
  start(emit: (k: Key) => void): void;
}

export const HOLD_MS = 550; // the contract's HOLD_OK_MS

const named: { [k: string]: Key } = {
  ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right',
  Escape: 'back', Backspace: 'back', ' ': 'playPause', s: 'stop', S: 'stop', ',': 'rewind', '.': 'fastForward',
  PageUp: 'channelUp', PageDown: 'channelDown', MediaPlayPause: 'playPause', MediaStop: 'stop',
  MediaRewind: 'rewind', MediaFastForward: 'fastForward',
  MediaPlay: 'play', MediaPause: 'pause', MediaTrackNext: 'next', MediaTrackPrevious: 'previous',
};

function isField(el: Element | null): el is HTMLInputElement {
  return !!el && el.tagName === 'INPUT';
}

/** The PC keyboard as a remote. In a text field the keys type, except Up, Down, Enter,
 *  Escape, and Left/Right past either end of the text, which move as on the TV. */
export function keyboardSource(): KeySource {
  return {
    start(emit) {
      let holdTimer = 0;
      let held = false;
      let down = false;
      document.addEventListener('keydown', e => {
        const field = document.activeElement;
        if (isField(field)) {
          const at = field.selectionStart === null ? 0 : field.selectionStart;
          const end = field.selectionEnd === null ? 0 : field.selectionEnd;
          const len = field.value.length;
          let k: Key | null = null;
          if (e.key === 'ArrowUp') k = 'up';
          else if (e.key === 'ArrowDown') k = 'down';
          else if (e.key === 'Enter') k = 'ok';
          else if (e.key === 'Escape') k = 'back';
          else if (e.key === 'ArrowLeft' && end === 0) k = 'left';
          else if (e.key === 'ArrowRight' && at === len) k = 'right';
          if (k) { e.preventDefault(); emit(k); }
          return;
        }
        if (e.key === 'Enter') {
          e.preventDefault();
          if (e.repeat || down) return;
          down = true; held = false;
          holdTimer = window.setTimeout(() => { held = true; emit('hold'); }, HOLD_MS);
          return;
        }
        let k: Key | undefined = named[e.key];
        if (!k && e.key.length === 1 && e.key >= '0' && e.key <= '9') k = e.key as Key;
        if (k) { e.preventDefault(); emit(k); }
      });
      document.addEventListener('keyup', e => {
        if (e.key !== 'Enter' || !down) return;
        down = false;
        clearTimeout(holdTimer);
        if (!held && !isField(document.activeElement)) emit('ok');
      });
    },
  };
}
