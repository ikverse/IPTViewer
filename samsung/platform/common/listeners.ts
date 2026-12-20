// A small list of listeners: `on` returns the function that removes the listener.

import type { Unsubscribe } from "../../contract/platform";

export class Listeners<T> {
  private list: Array<(value: T) => void> = [];

  on(listener: (value: T) => void): Unsubscribe {
    this.list.push(listener);
    return () => {
      this.list = this.list.filter((l) => l !== listener);
    };
  }

  emit(value: T): void {
    for (const l of this.list.slice()) {
      try {
        l(value);
      } catch (e) {
        // One faulty listener must not stop the others.
        setTimeout(() => { throw e; }, 0);
      }
    }
  }
}
