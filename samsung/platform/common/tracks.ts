// Readable names for audio and subtitle tracks, the same on the TV and the PC.
// Streams give languages as two- or three-letter codes ("ar", "ara", "eng"), often none at all,
// or "und" (undetermined). The name shown is the language's name, else the stream's own title,
// else "Track 1", "Track 2"; repeated names are numbered ("English 1", "English 2").

import type { Track } from "../../contract/platform";

const NAMES: { [code: string]: string } = {
  ar: "Arabic", ara: "Arabic", en: "English", eng: "English",
  fr: "French", fre: "French", fra: "French", de: "German", ger: "German", deu: "German",
  es: "Spanish", spa: "Spanish", it: "Italian", ita: "Italian", pt: "Portuguese", por: "Portuguese",
  nl: "Dutch", dut: "Dutch", nld: "Dutch", tr: "Turkish", tur: "Turkish", ru: "Russian", rus: "Russian",
  fa: "Persian", per: "Persian", fas: "Persian", ku: "Kurdish", kur: "Kurdish", he: "Hebrew", heb: "Hebrew",
  hi: "Hindi", hin: "Hindi", ur: "Urdu", urd: "Urdu", bn: "Bengali", ben: "Bengali", pa: "Punjabi", pan: "Punjabi",
  ta: "Tamil", tam: "Tamil", te: "Telugu", tel: "Telugu", ml: "Malayalam", mal: "Malayalam",
  el: "Greek", gre: "Greek", ell: "Greek", pl: "Polish", pol: "Polish", ro: "Romanian", rum: "Romanian", ron: "Romanian",
  sv: "Swedish", swe: "Swedish", no: "Norwegian", nor: "Norwegian", da: "Danish", dan: "Danish", fi: "Finnish", fin: "Finnish",
  zh: "Chinese", chi: "Chinese", zho: "Chinese", ja: "Japanese", jpn: "Japanese", ko: "Korean", kor: "Korean",
  id: "Indonesian", ind: "Indonesian", ms: "Malay", may: "Malay", msa: "Malay", th: "Thai", tha: "Thai",
  vi: "Vietnamese", vie: "Vietnamese", so: "Somali", som: "Somali", am: "Amharic", amh: "Amharic",
  sq: "Albanian", alb: "Albanian", sqi: "Albanian", sr: "Serbian", srp: "Serbian", hr: "Croatian", hrv: "Croatian",
  bs: "Bosnian", bos: "Bosnian", bg: "Bulgarian", bul: "Bulgarian", hu: "Hungarian", hun: "Hungarian",
  cs: "Czech", cze: "Czech", ces: "Czech", uk: "Ukrainian", ukr: "Ukrainian", az: "Azerbaijani", aze: "Azerbaijani",
};

/** Codes that mean "no language given". */
const NONE = new Set(["", "und", "unk", "mis", "mul", "zxx", "qaa", "n/a", "none", "unknown"]);

/** The language's name for a code, `undefined` for none, or the code in capitals when unknown. */
export function languageName(code: string | undefined): string | undefined {
  if (!code) return undefined;
  const c = code.trim().toLowerCase().replace(/[-_].*$/, ""); // "en-US" -> "en"
  if (NONE.has(c)) return undefined;
  if (NAMES.hasOwnProperty(c)) return NAMES[c];
  return /^[a-z]{2,3}$/.test(c) ? c.toUpperCase() : undefined;
}

/**
 * The language code in a track's details, wherever it is written: JSON keys `language`,
 * `lang`, `track_lang` (any case), or plain text like `language=eng`.
 */
export function languageIn(details: string | undefined): string | undefined {
  if (!details) return undefined;
  try {
    const v = JSON.parse(details) as { [k: string]: unknown };
    if (v && typeof v === "object") {
      for (const k of Object.keys(v)) {
        if (/^(language|lang|track_lang|tracklang)$/i.test(k) && typeof v[k] === "string" && v[k]) return v[k] as string;
      }
      return undefined;
    }
  } catch {
    // Not JSON: look for it as text.
  }
  const m = /(?:language|lang|track_lang)["'\s]*[:=]\s*["']?([A-Za-z]{2,3}(?:[-_][A-Za-z]{2})?)\b/i.exec(details);
  return m ? m[1] : undefined;
}

/** A track without its label yet. */
export type RawTrack = Omit<Track, "label">;

/** Gives every track its label: language name, else title, else "Track N" per kind; repeats numbered. */
export function labelTracks(raw: readonly RawTrack[]): Track[] {
  const counter: { [kind: string]: number } = {};
  const named = raw.map((t) => {
    counter[t.kind] = (counter[t.kind] || 0) + 1;
    const title = t.title && t.title.trim() && !/^(audio|text|video|subtitle)\//i.test(t.title) ? t.title.trim() : undefined;
    const base = languageName(t.lang) || title || `Track ${counter[t.kind]}`;
    return { track: t, base };
  });
  const total: { [key: string]: number } = {};
  for (const n of named) total[n.track.kind + "|" + n.base] = (total[n.track.kind + "|" + n.base] || 0) + 1;
  const seen: { [key: string]: number } = {};
  return named.map(({ track, base }) => {
    const key = track.kind + "|" + base;
    let label = base;
    if (total[key] > 1 && !/^Track \d+$/.test(base)) {
      seen[key] = (seen[key] || 0) + 1;
      label = `${base} ${seen[key]}`;
    }
    return { ...track, label };
  });
}
