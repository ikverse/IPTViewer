# Matches — beIN football schedule in Live TV

Approved by the user on 2026-12-18. Not built yet on any app. **Not in the mockup**: the
mockup stays as it is, and the PC app will be the reference once it is built.

The provider sends no guide (the Guide was removed on 2026-12-15). Matches brings back the
one part of a guide the family wants: which football match is on, when (in Egypt time),
and which beIN channel to open to watch it.

## Where it lives

- A pinned **Matches** entry at the top of Live TV's category list, above Favourites and
  All. While matches are live it shows a red dot and "N live" (e.g. "5 live").
- Picking Matches turns the channel list and the preview column into one grid of match
  cards. There is no video preview while Matches is chosen.
- Android phone: Matches is the first entry of the phone's Live TV category list; a tap on
  a card plays the channel.
- Hidden completely when Settings › Matches is off.

## The cards

- Three cards per row (437 × 196 on the 1920 stage, 24 apart), grouped under headings:
  **Live now**, **Today**, **Tomorrow · Sat 19 Dec**, then one heading per later day.
- Above the grid, filter buttons: **All**, then one per competition in the schedule
  (Premier League, LaLiga, CAF Champions League, CAF Confederation Cup, French Cup, …).
  Styled like the Movies filter tabs.
- Each card, on the `surface` colour with 12 px corners:
  - **Top line**: the competition (muted) on the left. On the right a red **LIVE** badge
    for a live match, or the start time in large bold text for a coming one.
  - **Two team lines**: the team's logo (36 px) and its name in bold. A long name is cut
    with "…".
  - **Bottom line**, above a thin divider: "▶ BEIN SPORT 1" (the channel) on the left;
    "since 20:58" on a live match or "OK opens the channel" on a coming one.
- The highlighted card is white with dark text, the app's usual highlight.
- OK or a click plays the card's channel at its default quality, as picking a channel in
  Live TV does. Back from the player returns to Matches, to the same card. Quality is
  changed in the player, through its Quality button.
- When a match is on two or more of the user's channels, the bottom line lists each
  channel; moving down to it picks one. The order: main beIN SPORTS 1–9, then AFC, XTRA,
  MAX.
- A coming match opens its channel too (whatever is on it now).

## Times: Egypt time

- Every time is shown in Egypt time, using the **Africa/Cairo** time-zone rules, never a
  fixed +2: Egypt has had summer time again since 2023 (UTC+2 in winter, UTC+3 in summer).
- Times use the same 24-hour form as the top bar's clock ("20:58").
- The time shown is beIN's broadcast start, usually 10–30 minutes before kick-off.
- Day headings (Today, Tomorrow, the weekday) are worked out in Egypt time too.
- "Live now", "since …" and the "N live" count come from the saved start and end times
  and the clock: they need no network.
- The Cairo rules are written into the shared core (no time-zone database on the TV or in
  WebAssembly): summer time from the last Friday of April to the last Thursday of October,
  as Egypt has used since 2023. If Egypt changes the rule, the core changes with it.

## Where the schedule comes from

beIN's own public schedule, no key and no account (the open-source iptv-org guide project
reads it the same way):

- Channel list: `https://www.beinsports.com/api/opta/tv-channel?region=en-mena`
  (40 channels, each with an id).
- Programmes: `https://www.beinsports.com/api/opta/tv-event?startBefore=<UTC>&endAfter=<UTC>&limit=5000&channelIds=<id>&channelIds=<id>…`
  — one call for all channels (repeat `channelIds`; a comma list is refused). Without
  `limit` it returns only 100 rows.
- Each row has `startDate` and `endDate` (UTC), `live` (true for a live broadcast, false
  for a replay), `category` (e.g. "English Premier League", "CAF Champions league",
  "Football"), `title` ("Arsenal vs Manchester United - English Premier League 2026/2027 -
  Week 17") and `data.ChannelName` ("beIN SPORTS 1").
- It reaches about a week ahead, with most entries in the next 3–4 days.

What is kept, everything else thrown away while reading:

- Rows with `live` true.
- Football only: the football categories (leagues, cups, CAF, "Football"); not NBA, NFL,
  tennis, boxing, "Sports General" or news.
- Channels the user's provider carries (see below); beIN's English and French channels
  (EN 1–2, FR 1–2), NBA and 4K are left out when the provider has no match for them.
- The same match on several channels becomes one card with several channels. Matched by
  the title's teams and a start within an hour.
- The teams are the title's text before the first " - ", split at " vs ".

The kept list is small (about 125 matches a week, about 20 KB) and is saved on the device,
with the time it was fetched. It is the same for every provider; only the linking to
channels (below) is worked out per provider.

## Linking a match to the user's channel

beIN's names are matched to the provider's channel names, ignoring case, spaces, dots and
dashes, and "SPORT" / "SPORTS":

| beIN schedule | Provider (as seen on 2026-12-18) |
|---|---|
| beIN SPORTS 1 … 9 | BEIN SPORT 1 … 9 |
| beIN SPORTS XTRA 1 … 9 | beIN SPORTS XTRA 1 … 3 |
| beIN SPORTS MAX 1 … 6 | BeinSport.Max4 … Max8 |
| beIN SPORTS 1 … 6 AFC | beIN SPORT AFC 1 … 5 |
| beIN SPORTS NEWS | BEIN-SPORTS NEWS |

- The match is linked to the channel (the group of versions), and plays its default
  version through the existing version picker.
- A beIN channel the provider does not carry gets no button. A match with none of its
  channels in the user's list still shows, with "Not in your channels" in grey on its
  bottom line, and OK does nothing.
- The rules live in the shared core, with the provider's names read from the saved
  catalogue, so a provider that writes the names differently only needs a new rule.
- **To check on the real list:** the provider numbers its MAX channels 4 … 8 where beIN
  says MAX 1 … 6. The core links them by name; whether "BeinSport.Max4" really shows
  beIN SPORTS MAX 4 (and not MAX 1) has not been checked on the live stream.

## Team logos

- Looked up in this order, by the team's name from beIN's title:
  1. **ESPN**'s public scoreboard (no key): one call per league and day gives every team's
     name and logo. Covers the European leagues and cups well; it has no logos for most
     African clubs. Downloaded shrunk to 80 px through ESPN's image service
     (`https://a.espncdn.com/combiner/i?img=/i/teamlogos/soccer/500/<id>.png&h=80&w=80`,
     about 10 KB instead of 185 KB).
  2. **TheSportsDB** team search (`searchteams.php?t=<name>`) with the public test key
     "123" from its own documentation (no sign-up, no account). Covers the African clubs
     and small French clubs. Downloaded at its `/tiny` size (about 10 KB).
  3. Otherwise the team's initials in a grey circle.
- Names are compared without accents, case or small words ("Esperance de Tunis" =
  "Espérance de Tunis").
- **Each team is looked up once, ever.** The logo and the name it was found under are saved
  on the device with the posters. A team with no logo anywhere is looked up again after a
  week, not before.
- Only for cards on screen, at most 2 downloads at a time, after the cards are drawn. The
  initials show first and the logo fades in; nothing moves.
- **Samsung TV:** keeps the logo addresses only (saved with the schedule); the TV's web
  engine fetches and caches the pictures itself, so the app stores no picture files. The
  TV also shows 3 days ahead instead of 7, and sends the TV's own browser User-Agent to
  beIN (a page script may not set it).

## Keeping the app fast

- The schedule is downloaded and read on a background task, as the catalogue refresh is.
  Scrolling, Live TV, movies and playback are never blocked by it.
- When it is fetched:
  - once shortly after the app starts, after the catalogue is ready;
  - then every 3 hours while the app is open;
  - straight away when Settings › Matches is turned on;
  - and from Try again.
  It is **held while a video is playing**, and runs when playback stops.
- It is never fetched when Matches is opened: the screen always opens from the saved list.
- PC and Android ask for 7 days at a time (about 0.6 MB to download, 7 MB unpacked, read
  without keeping it). The **Samsung TV asks for 3 days**, which keeps the file it reads
  small.
- Memory: the saved list (about 20 KB) and the logos of the cards on screen.

## Settings › Matches

- A switch in Settings: **Matches**, with the line "Football matches on beIN, in Live TV".
  On by default.
- **Off**: no schedule or logo downloads at all, and Matches is gone from Live TV. The
  saved list and logos stay on the device.
- **On again**: the schedule is downloaded straight away; Matches shows the saved list (or
  the loading message) meanwhile.
- Kept with the other settings, so Export / Import settings carries it.

## Messages

- Nothing saved yet and the download failed: "Couldn't load the match schedule." with a
  **Try again** button.
- Showing the saved list because the last download failed: a small line under the filters,
  "Schedule from 16:10".
- Nothing to show: "No matches on beIN in the next 7 days." (3 days on the Samsung TV).
- A filter with nothing left in it falls back to All.

## Not in this version

- Live scores and the match minute (ESPN's scoreboard has them; could come later).
- Channels other than beIN (Thmanyah, AD Sports, ON Time Sports, …); Yallakora lists them
  on match day and could fill this in later.
- Favourite teams, reminders.
- A Matches row on Home.

## Checked on 2026-12-18

- beIN's feed answered from here with no key: 40 MENA channels; 3,070 rows for a week, 205
  of them live; 125 live on channels the provider has.
- ESPN had logos for every European team tried; TheSportsDB had every African and small
  French club tried (16 of 16 teams on the preview's cards had a logo).
- The preview with logos was shown to the user and approved; its look is described above.
