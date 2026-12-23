// The part of LG's own object (`PalmSystem`, present in every webOS app) that the platform
// uses. It is missing in a PC browser.

export interface PalmSystem {
  /** Leaves the app for the TV's home, as the remote's Back does on an app's first screen. */
  platformBack?(): void;
}

/** LG's object, if this page runs on an LG TV. */
export function palmSystem(): PalmSystem | undefined {
  return (window as unknown as { PalmSystem?: PalmSystem }).PalmSystem;
}
