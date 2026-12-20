// A pretend TV platform for the PC browser: the keyboard is the remote, the browser's own
// online/offline and page visibility stand in for the TV's. For tests,
// window.__setOnline(false) shows the no-internet bar.

import type { Platform } from '../services.ts';
import { keyboardSource } from '../focus/keys.ts';

export function standInPlatform(): Platform {
  const nets: ((on: boolean) => void)[] = [];
  let on = navigator.onLine;
  const set = (v: boolean) => { if (v === on) return; on = v; nets.forEach(f => f(v)); };
  window.addEventListener('online', () => set(true));
  window.addEventListener('offline', () => set(false));
  (window as any).__setOnline = set;
  return {
    keys: keyboardSource(),
    onOnlineChange: f => { nets.push(f); return () => { const i = nets.indexOf(f); if (i >= 0) nets.splice(i, 1); }; },
    online: () => on,
    onBackground: f => document.addEventListener('visibilitychange', () => f(document.hidden)),
    screenSaver: v => { (window as any).__screenSaver = v; },
    exit: () => { document.body.innerHTML = '<p style="color:#8E8A82;font:24px Manrope;padding:80px">The app closed (stand-in).</p>'; (window as any).__exited = true; },
  };
}
