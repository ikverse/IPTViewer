// Turns key presses into the remote's `KeyEvent`s, the same on the TV and the PC.
// Each side gives its own table from a browser key event to a `RemoteKey`.
//
// OK: a short press sends `ok` (hold: false) when let go; held for HOLD_OK_MS it sends one
// `ok` (hold: true) at that moment and nothing when let go. Other keys are sent when pressed,
// and again with `repeat: true` while held.
// In a text field the keys type, except Up, Down, OK, Back, and Left / Right past either end of
// the text, which move as everywhere else (the same rule as the screens' keyboard stand-in).

import type { KeyEvent, RemoteKey, Unsubscribe } from "../../contract/platform";
import { Listeners } from "./listeners";

export const HOLD_OK_MS = 550;

export type KeyTable = (e: KeyboardEvent) => RemoteKey | null;

function isField(el: Element | null): el is HTMLInputElement | HTMLTextAreaElement {
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA");
}

export class KeyReader {
  private readonly listeners = new Listeners<KeyEvent>();
  private started = false;
  private okDown = false;
  private okHeld = false;
  private holdTimer = 0;

  constructor(private readonly table: KeyTable, private readonly target: EventTarget = document) {}

  on(listener: (event: KeyEvent) => void): Unsubscribe {
    this.start();
    return this.listeners.on(listener);
  }

  private start(): void {
    if (this.started) return;
    this.started = true;
    this.target.addEventListener("keydown", (e) => this.down(e as KeyboardEvent), true);
    this.target.addEventListener("keyup", (e) => this.up(e as KeyboardEvent), true);
    // A lost key-up (the app went to the background mid-press) must not leave OK stuck down.
    window.addEventListener("blur", () => this.reset());
  }

  private send(key: RemoteKey, repeat = false, hold = false): void {
    this.listeners.emit({ key, repeat, hold });
  }

  private down(e: KeyboardEvent): void {
    const key = this.table(e);
    if (!key) return;
    const field = document.activeElement;
    if (isField(field)) {
      const at = field.selectionStart === null ? 0 : field.selectionStart;
      const end = field.selectionEnd === null ? 0 : field.selectionEnd;
      const len = field.value.length;
      const moves =
        key === "up" || key === "down" || key === "ok" || key === "back" ||
        (key === "left" && end === 0) || (key === "right" && at === len);
      if (!moves) return;
      e.preventDefault();
      if (key === "ok" && e.repeat) return;
      this.send(key, key === "ok" ? false : e.repeat);
      return;
    }
    e.preventDefault();
    if (key === "ok") {
      if (e.repeat || this.okDown) return;
      this.okDown = true;
      this.okHeld = false;
      this.holdTimer = window.setTimeout(() => {
        this.okHeld = true;
        this.send("ok", false, true);
      }, HOLD_OK_MS);
      return;
    }
    this.send(key, e.repeat);
  }

  private up(e: KeyboardEvent): void {
    if (this.table(e) !== "ok" || !this.okDown) return;
    e.preventDefault();
    const held = this.okHeld;
    this.reset();
    if (!held) this.send("ok");
  }

  private reset(): void {
    clearTimeout(this.holdTimer);
    this.okDown = false;
    this.okHeld = false;
  }
}
