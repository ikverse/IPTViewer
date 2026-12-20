// Settings › Export and Import: `IPTViewer-settings.json` on a USB stick, as the PC does it
// with a file (pc/crates/app/src/app.rs, export_settings / import_settings). The file holds the
// shared settings and, per provider by name, My list, favourite channels, skip marks and watch
// positions. Never a login, an address or a stream link: the brain writes it.
//
// Import is two presses, as on the PC: the first reads the file and shows what it would add,
// the second adds it.

import type { Brain, ProviderLibrary } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import type { Account } from "./account";
import { SETTINGS_KEY, asBytes } from "./saving";

// The core's words (core/src/backup.rs)
const FILE_NAME = "IPTViewer-settings.json";
const NOTHING_NEW = "Nothing new in this settings file.";
const IMPORTED = "Settings imported";
const NOT_SAVED = "The settings file could not be saved.";
const NOT_READ = "The settings file could not be read.";
const NO_STICK = "No USB stick found. Put one in, then try again.";

const decoder = new TextDecoder();

export class Backup {
  /** the file read by the first Import press, waiting for the second */
  private pending: string | null = null;

  constructor(private readonly core: Brain, private readonly tv: TvPlatform, private readonly account: Account) {}

  private openName(): string {
    const p = this.account.current ? this.account.providers.get(this.account.current) : undefined;
    return p ? p.name : "";
  }

  /** The providers not open now, with what is saved for each. */
  private async others(): Promise<ProviderLibrary[]> {
    const out: ProviderLibrary[] = [];
    for (const p of this.account.providers.list) {
      if (p.id === this.account.current) continue;
      const text = await this.tv.storage.load(p.id, "watchState").catch(() => undefined);
      out.push({ name: p.name, library: asBytes(text) });
    }
    return out;
  }

  private stick(): Promise<boolean> {
    return this.tv.usb.available().catch(() => false);
  }

  async exportFile(): Promise<string> {
    this.pending = null;
    if (!(await this.stick())) return NO_STICK;
    try {
      const text = await this.core.exportSettings(this.openName(), await this.others());
      await this.tv.usb.writeSettings(text);
      return "Settings saved to " + FILE_NAME;
    } catch {
      return NOT_SAVED;
    }
  }

  /** First Import press: what the file would add, or the words to show instead. */
  async preview(): Promise<{ lines: string[]; message?: string }> {
    this.pending = null;
    if (!(await this.stick())) return { lines: [], message: NO_STICK };
    let text: string;
    try {
      text = await this.tv.usb.readSettings();
    } catch {
      return { lines: [], message: NOT_READ };
    }
    try {
      const r = await this.core.previewImport(text, this.openName(), await this.others());
      if (!r.changes) return { lines: [], message: NOTHING_NEW };
      this.pending = text;
      return { lines: r.lines };
    } catch (e) {
      // "This is not an IPTViewer settings file." or "… from a newer IPTViewer."
      const m = e && (e as { message?: unknown }).message;
      return { lines: [], message: typeof m === "string" && m ? m : NOT_READ };
    }
  }

  /** Second Import press: add the file's lists and settings. */
  async apply(): Promise<string> {
    const text = this.pending;
    this.pending = null;
    if (!text) return "";
    try {
      const r = await this.core.mergeImport(text, this.openName(), await this.others());
      // the open provider's library is saved by the brain's own save signal; the rest here
      await this.tv.storage.saveApp(SETTINGS_KEY, decoder.decode(r.settings));
      for (const lib of r.libraries) {
        const p = this.account.providers.list.filter((x) => x.name === lib.name && x.id !== this.account.current)[0];
        if (p) await this.tv.storage.save(p.id, "watchState", decoder.decode(lib.library));
      }
      return IMPORTED;
    } catch {
      return NOT_READ;
    }
  }

  /** Anything but the second press drops a waiting import. */
  drop(): void {
    this.pending = null;
  }
}
