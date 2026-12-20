# What the provider sends

Measured on 2026-12-12 from the six list files in `sample/` (saved by the user; they hold no login).

## Size
- 1,642 channels, 20,448 movies, 8,237 series; 66 / 89 / 98 categories.
- After merging copies: 1,341 channels, 17,116 movies, 6,487 series.

## What is missing
- No genre, plot, year or rating on any movie or series.
- No guide link on any channel, and no catch-up.
- Logos on 23 channels only.
- Posters are present on nearly every movie and series.

So every tag comes from category names and titles, and the guide may be empty.

## Not yet checked (needs the login; the user runs it)
- What the guide request returns for a channel.
- Whether the per-series request sends episode images, plots and lengths.
- How many streams the account allows at once.

## How names are written
- Channel country is the category ("EGYPT CHANNELS"), not a prefix on the name.
- One channel comes in up to 10 versions ("BEIN SPORT 1 MINI 512K" … "H265 POWER 8M");
  "MBC 1" and "MBC1 HD" are the same channel. Show one channel with a version picker.
- Quality sits at the start, the end, in brackets, or glued to Arabic text
  ("HD الكينج", "… HD", "[SD] Knight And Day").
- Bracket codes ("[D]", "[C]", "(AC)") are shorthand for the category a copy came from and
  mean different things in different categories. Drop them and read the category.
- Genre, year, country, collection (Ramadan + year, Netflix, Top IMDb, Marvel & DC, classic,
  recently added), actor shelves ("TOM CRUISE MOVIES") and dubbed/subtitled (مدبلج / مترجم)
  are in category names. HENDY = Hindi, TURKY = Turkish.
- "TO 2021" and "2022-2023" in a category are ranges.
- Language: a category name ("EN | 2026", "INDIAN") or the name's script (Arabic,
  Cyrillic, Devanagari…) gives it. Latin letters do not, and on provider 2 half the movies
  sit only in genre, studio or actor shelves ("HORROR MOVIES", "NETFLIX", "Jackie Chan"),
  so a Latin-alphabet title with no language takes the one that at least 80% of the
  Latin-alphabet titles in one of its categories share (5 or more of them: the Amitabh
  Bachchan shelf gives Hindi), else English (2026-12-14). Known mistakes: foreign films in
  general shelves ("Le Pacte des loups") and anime series read as English; "انمي" in a
  movie category means animation, not Japanese anime. "Language" is the original
  language: Turkish series dubbed into Arabic stay Turkish, Western cartoons dubbed into
  Arabic are English.
- Wrestling (WWE) and sports shows are listed as movies, a new episode every week.
- A bare year at the end of a title is a tag only when it repeats the category year or
  follows an Arabic title ("Wonder Woman 1984" keeps its number).
- Unclosed brackets ("Zootopia ( 2016") and dotted titles ("The.Whisper") occur.
- About 15–20% of entries are copies of a title in another quality or category. Merge them
  into one entry carrying all their tags. The merge key must work in any script
  (Arabic, Tamil, Cyrillic), not only Latin letters.

## Tag coverage with the current rules (full lists)
| | Language | Country | Year | Genre | Quality | Collection | Actor | Audio |
|---|---|---|---|---|---|---|---|---|
| Movies | 90% | 1% | 26% | 45% | 9% | 24% | 4% | 12% |
| Series | 89% | 17% | 57% | 23% | 5% | 25% | 0% | 7% |
| Channels | – | 63% | – | 23% | 33% | – | – | – |

Categories that give no tag: MOVIES & SERIES, DISCOVERY MOVIES, TOM & JERRY, SCIENCE SERIES,
and the provider's own audio-book, podcast, party and sport-club categories.

Those were the mockup's rules. The reference is now the Rust core (`core/`, see
`docs/pc-architecture.md`); `cargo run -p iptviewer-core --release --example provider-report -- <folder>`
prints the coverage for any folder of lists. With the generic rules (2026-12-13) provider 1
gives movies 92% language, 45% genre; series 89% / 24%; channels 63% country; 30 of 23,566
titles without a tag (was 63).

# Provider 2

Measured on 2026-12-13 from the six list files in `sample/provider2/` (saved by the user; no
login). The same rules read both providers; nothing in the code is specific to either.

## Size
- 12,649 channels, 20,255 movies, 8,480 series; 151 / 139 / 95 categories.
- After merging copies: 11,075 channels, 18,290 movies, 8,107 series.

## What it sends that provider 1 does not
- Series: genre on 6,664 (mostly in Arabic, several genres per field: "دراما / كوميديا",
  "حركة ومغامرة"), release date on 7,230 (YYYY-MM-DD), cast on 6,500, plot on 4,083, rating
  on 5,919, director.
- Movies: rating on 16,680 and an `is_adult` flag. The flag is set on about 1,600 ordinary
  films, so it is not used for anything.
- Logos on 5,901 channels. Guide ids on 2 channels; no catch-up.

## How names are written
- Categories are bilingual, in parts: "EN | 2026| اجنبي", "RAMADAN | 2026 | مصر",
  "Egypt - مصر", "Name-الاسم", "Name (الاسم)", "Gaza || غزه". Short forms: EN, TR, AR, RM
  (Ramadan). Misspellings: TURKY, FANTSAY, SCIFI, SUPERHEROS.
- Actor shelves are "Latin name | Arabic name" or "Latin name - Arabic name", not only
  "NAME MOVIES"; generic shelves ("ROMANTIC MOVIES", "3D MOVIES") look the same, so a word
  the word file knows is never read as an actor.
- About 9,400 channel names start with a code: "USA: …", "DE| …", "VIP AT: …". The codes are
  not always ISO ("KU", "IRQ", "NGR", "DS", "VIP"); categories mixing countries ("Africa")
  carry one code per channel.
- Series names carry the season or part: "S01-S04", "S3 - S6", "Season 2", "الموسم الثاني",
  "الجزء 3", "م 1-2", "ج2". Before the generic rules 88 series appeared once per season.
- Titles with dots for spaces ("Name.Of.Film.2020"), a trailing dot, empty brackets,
  quality and audio in brackets ("[HD]", "(مدبلج)"), and "PURE" as a bracket code.
- One name can cover films of different years (remakes); the year in the name keeps them
  apart.

## Coverage, before and after the generic rules
| | Before | After |
|---|---|---|
| Titles with no tag | 6,624 of 26,559 | 915 of 26,397 |
| Movies with a language | 22% | 50% |
| Series with a genre / year | 12% / 27% | 88% / 89% |
| Channels with a country | 32% | 81% |
| Movies merged across different years | 5 | 0 |
| Series split by season | 88 | 2 |
| Channel names still starting with a code | 8,750 | 44 |

Most of the 915 untagged titles are in "ON DEMAND | طلبات عملاء" (customer requests), a
"no subtitles" shelf, a silent-film actor shelf named without "MOVIES", "COURSES" and similar
mixed shelves, where the category says nothing about the title.
