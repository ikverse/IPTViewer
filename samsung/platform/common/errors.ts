// Platform errors in plain words, and hiding the login in any text before it is shown or logged.

import type { PlatformError, PlatformErrorKind } from "../../contract/platform";

export class PlatformFailure extends Error implements PlatformError {
  readonly kind: PlatformErrorKind;
  readonly status?: number;
  constructor(kind: PlatformErrorKind, message: string, status?: number) {
    super(message);
    this.name = "PlatformError";
    this.kind = kind;
    if (status !== undefined) this.status = status;
  }
}

/** Words to hide everywhere, added by `Network.hideInErrors` (the login's user name and password). */
const secrets = new Set<string>();

export function addSecrets(words: readonly string[]): void {
  for (const w of words) if (w && w.length >= 2) secrets.add(w);
}

/**
 * Hides logins in a text: the user and password parts of Xtream addresses
 * (`username=..&password=..` and `/live|movie|series/<user>/<pass>/`), and every word given to
 * `addSecrets`.
 */
export function hideSecrets(text: string): string {
  let out = text
    .replace(/([?&](?:username|password)=)[^&#\s"']*/gi, "$1***")
    .replace(/(\/(?:live|movie|series|timeshift)\/)[^/\s"']+\/[^/\s"']+\//gi, "$1***/***/");
  for (const s of secrets) out = out.split(s).join("***");
  return out;
}

/** A failure with its message cleaned of any login. */
export function fail(kind: PlatformErrorKind, message: string, status?: number): PlatformFailure {
  return new PlatformFailure(kind, hideSecrets(message), status);
}
