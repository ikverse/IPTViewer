# Features — what each app has

One line per feature. A new feature or change is added here, and to the mockup, before it is
built; each app ticks it when it lands. Brain features live in the shared Rust core
(`core/`, moved out of `pc/crates/core` on 2026-12-15) and reach every app
that uses the core. Where the PC app and the mockup differ, the PC app is the reference.

Marks: ✅ done · 🔨 being built · ⬜ not yet · — not on this device (reason in Notes)

| Feature | Part | PC | Samsung | Android | Notes |
|---|---|---|---|---|---|
| **Providers** | | | | | |
| Sign in (Name, address, username, password with Show/Hide) | screens | ✅ | ⬜ | ✅ | Android (2026-12-18): the PC's checks and words (a name is needed; the address must look like http://provider.example:8080), the cursor goes to the field to fix |
| Several providers, Choose a provider, Switch, Remove | screens + brain | ✅ | ⬜ | ✅ | Android (2026-12-18): Remove asks with a second press ("Press again to remove"), as on the PC |
| Edit a provider (2026-12-15): the Sign in form filled in; an empty password keeps the saved one | screens + brain | ✅ | ⬜ | ✅ | **Not in the mockup** |
| Account status line (Active until…, Expired, …) | brain | ✅ | ⬜ | ✅ | |
| First sync with progress; daily and on-demand refresh | brain | ✅ | ⬜ | ✅ | Android (2026-12-18): a failed first download goes back to Sign in with the PC's message under the fields. The provider stays saved, so its fields are filled and the password is not retyped (the PC asks for it again) |
| Background refresh and the refresh button (2026-12-18): the loading-bars screen shows only when there is no saved catalogue (a new provider, the first sign-in, Try again). Every other refresh runs in the background. A round refresh button in the top bar, between the clock and the profile circle, starts one: its arrows turn in coral while it runs, then a tick with "Catalogue updated" or a warning sign with "Couldn't refresh. Your saved catalogue is still here." shows for a moment. Settings › Refresh catalogue now does the same. A refresh the app starts itself turns the button too, without a toast. Refresh catalogue is no longer in the profile menu | screens + brain | ✅ | ✅ | ✅ | **Not in the mockup**. Android: the button is in the header, between Search and the profile circle (the phone header has no clock), on Home, Live TV, Movies and Series |
| Refresh on opening (2026-12-18): a provider's catalogue is refreshed in the background the first time it is opened after the app starts; the daily refresh stays for an app left open | brain | ✅ | — | ✅ | **Not in the mockup**. Asked for the PC only; the Samsung app keeps the daily refresh. Android (2026-12-18): also the provider the app opens on by itself at start, since Android opens straight on Home |
| Login kept safe on the device | device | ✅ | ⬜ | ✅ | PC: Windows credential store. Android: Keystore-encrypted store |
| Account expired screen, no-internet bar | screens | ✅ | ⬜ | ✅ | |
| **Browsing** | | | | | |
| Home: banner and rows, sideways rows, empty rows left out | screens | ✅ | ⬜ | ✅ | |
| Home banner (2026-12-14): turns through the 5 newest movies with a poster (no Wrestling or Sports), every 8 s; paused while a banner button is highlighted, on other screens and in the player. Left on Play / Right on Add to my list turn it by hand (focus stays on the button); dots show which movie is on and can be clicked; round arrows at its sides on mouse hover; the movie's name is 64px (the mockup's 88px cut long names short) | screens | ✅ | ⬜ | ✅ | **Not in the mockup** (the user chose to leave the mockup as it is). The rows leave out the banner's first movie only |
| Home rows (2026-12-14): after the banner (row above): Continue watching; Recently added Arabic movies, English movies, Arabic series, English series (newest first by the provider's date); My list; Because you watched X; an actor's row; Ramadan {year}; Top rated (this year and last). No "On now" row | screens + brain | ✅ | ⬜ | ✅ | **Not in the mockup**: the user chose to leave the mockup as it is, so its Home is out of date. Series sort by `last_modified`, which a new episode moves on. No dates from a provider: the provider's "Recently added" category is used. The movie rows leave out the Wrestling and Sports genres (weekly WWE shows) |
| Continue watching live TV (2026-12-18): a Home row straight under Continue watching with the 10 channels watched last, newest first (opening a channel, CH+/−, Next/Previous or another quality moves it to the front). Wide tiles in the channel's colour with its name, no bar, a red LIVE badge before "num · category"; a tile plays the channel in the quality last picked; the heart is its favourite, the X asks "Remove from Continue watching live TV?" (holding OK or a long press: the same two). Kept per provider; Clear watch history empties it. Row left out while empty | brain + screens | ✅ | ⬜ | ✅ | **Not in the mockup**. Samsung: built, checked only with the type check and the stand-in; not seen on a TV yet |
| Language for Latin-alphabet titles with none from category or script: the shared language of their category, else English | brain | ✅ | ⬜ | ✅ | Rules in `docs/provider-findings.md`. Not in the mockup's rules |
| Live TV: categories, channels, preview, favourite star, filter panel | screens | ✅ | ⬜ | ✅ | |
| Live TV rows (2026-12-15): categories 360 wide, channels 680; each channel row shows its number and name, numbers in a fixed column so every name starts at the same place | screens | ✅ | ⬜ | ✅ | **Not in the mockup** |
| One channel, several versions (version picker) | brain | ✅ | ⬜ | ✅ | |
| Live TV preview: quality buttons; picture plays the default (2026-12-18): the preview's line is "num · category", then "Quality" and one button per version (best first), the first marked Default; the picture or the channel row plays the default, a quality button plays that version | screens | ✅ | ✅ | ✅ | **Not in the mockup** |
| Catalogue lists download at the same time, with live progress (2026-12-18): after the account check the six lists are asked for together (the TV two at a time); each sync row says Waiting, "Downloading · 4.2 MB" or its count; one list failing ends the sync as before | sync | ✅ | ✅ | ✅ | **Not in the mockup** |
| No guide (2026-12-15): the Guide screen, programme lines, now/next and the live player's Start over are removed | screens | ✅ | ⬜ | ✅ | **Not in the mockup**, which still shows a guide. The provider sends none. `epg_channel_id` stays in the saved catalogue |
| Live TV › Matches (2026-12-18): a pinned Matches entry at the top of the categories ("N live" while matches are on) shows beIN's football schedule as cards with team logos, in Egypt time, grouped Live now / Today / Tomorrow / each day, with competition filters; a card plays its beIN channel. Schedule from beIN's free feed in the background (after start, every 3 hours, held during playback); logos from ESPN, then TheSportsDB, saved once | brain + screens | ✅ | ✅ | ✅ | **Not in the mockup**. Design: `docs/matches.md`. Samsung: 3 days at a time instead of 7 |
| Movies / Series grids, full list with no cap | screens | ✅ | ⬜ | ✅ | |
| Eight filters read from the provider's text, sliding value row, "Other" | brain + screens | ✅ | ⬜ | ✅ | |
| Copies of a title merged into one entry | brain | ✅ | ⬜ | ✅ | |
| Detail page with seasons and episodes | screens | ✅ | ⬜ | ✅ | |
| Back on the detail page and the mouse's Back button (2026-12-18): a Back button at the top left of the movie and series page, above the poster (Up from Play reaches it); it and the mouse's Back side button (on every screen) go back as Esc does, to the same poster, filters and scroll place | screens | ✅ | — | ✅ | **Not in the mockup**. Samsung: the remote's Back already does it. Going back now also puts the scroll place back as it was. Android (2026-12-18): the wide layout has the Back button above the poster, styled like the player's Back; the phone keeps its back arrow; Back returns to the same poster |
| My list, favourite channels | brain + screens | ✅ | ⬜ | ✅ | |
| Tile buttons (2026-12-15): a heart (My list) on the highlighted poster; on a highlighted Continue watching tile the heart on the left and a remove cross in the corner, which asks "Remove from Continue watching?" | screens | ✅ | ⬜ | ✅ | **Not in the mockup**. PC: mouse only. TVs: holding OK on a tile opens a small menu with the same actions. Android (2026-12-18): the heart and the cross are always shown with touch (a filled heart: in My list); with a mouse or keyboard they show on the highlighted tile, as on the PC. Long press still opens the menu, as an extra |
| Posters: provider, then TVmaze, then Wikipedia (no keys) | brain | ✅ | ⬜ | ✅ | |
| Missing poster from a frame of the stream | device | ✅ | — | ✅ | Samsung: AVPlay cannot save frames. Android (2026-12-18): as the PC, a frame about 10% in (after 3 s of playing, never live), used when the provider and the poster services have none |
| Arabic titles in Noto Sans Arabic at the asked weight | screens | ✅ | ⬜ | ✅ | |
| **Search** | | | | | |
| Smart search, English and Arabic words as filters, typo tolerance | brain | ✅ | ⬜ | ✅ | Shared test cases |
| On-screen English/Arabic keyboard | screens | ✅ | ⬜ | — | Not on Android, by the user's choice, 2026-12-18: the device's own keyboard everywhere (phone, tablet, foldable) |
| Search results show posters and channel logos (2026-12-15) | screens | ✅ | ⬜ | ✅ | |
| Voice search | device | — | ⬜ | ⬜ | Remote microphone where offered. Android: comes with Google TV |
| **Player** | | | | | |
| Play live, movies, episodes; Back at the top | screens + device | ✅ | ⬜ | ✅ | |
| Audio and subtitles; Quality (versions / copies) | screens + device | ✅ | ⬜ | ✅ | |
| Player Settings button at the right end (2026-12-15): Audio and subtitles, skip marks | screens | ✅ | ⬜ | ✅ | **Not in the mockup** |
| Episodes panel in the player for series; no time bar on live channels (2026-12-15) | screens | ✅ | ⬜ | ✅ | **Not in the mockup** |
| Icons on the player buttons (2026-12-15): rewind and forward on −10s / +10s, list on Channels and Episodes, layers on Quality, gear on Settings | screens | ✅ | ⬜ | ✅ | **Not in the mockup**. Android (2026-12-18), as on the PC: a mute button and a volume bar before Settings (the device's media volume), the play/pause sign in the middle, a time bar that can be dragged with the time over the finger, and "+10s · 12:34" when the controls are hidden |
| Player side panels (2026-12-15): Back alone on the top row, the title on its own line under it; Back in Audio and subtitles returns to Settings, elsewhere it closes the panel | screens | ✅ | ⬜ | ✅ | **Not in the mockup**. The Back key does the same |
| Esc leaves full screen first (2026-12-18): while the window is full screen Esc only leaves full screen, on every screen; otherwise it is Back. Backspace and the player's Back button still leave the player and keep full screen | screens | ✅ | — | ✅ | **Not in the mockup**. Android (2026-12-18): F and full screen only in a resizable (desktop or freeform) window, Android 14 and later; elsewhere Esc is Back |
| Channel up/down, quick channel list | screens | ✅ | ⬜ | ✅ | Android phone: the player's Channels list; CH+/CH− come with Google TV. Android (2026-12-18), as on the PC: Previous / Next go through all channels in number order; the Channels list and the top line use the channel's own category; with the controls hidden a message names the channel |
| Next episode | screens | ✅ | ⬜ | ✅ | Android (2026-12-18): at the end of a movie or episode the player stops there, paused, with the controls, as on the PC (nothing starts by itself); Skip credits on a movie or the last episode goes to the end |
| Resume 5 s earlier, finished at 95%, Continue watching | brain | ✅ | ⬜ | ✅ | |
| "Where I left off" picture | device | ✅ | — | ✅ | Samsung: provider picture or poster |
| Skip intro / outro from the user's marks | brain + screens | ✅ | ⬜ | ✅ | |
| Stream error: Try again, Try another version | screens | ✅ | ⬜ | ✅ | |
| Keyboard shortcuts | device | ✅ | — | ✅ | TVs use the remote's buttons. Android (2026-12-18): with a keyboard attached, the PC's player keys (Space or K, ← →, ↑ ↓ volume, M, F, S or A, C, N, I, O, 0 – 9, Esc, Backspace) and / for Search; Settings lists them only while a keyboard is attached |
| Remote buttons (media keys, CH+/CH−, numbers) | device | — | ⬜ | ⬜ | Android: comes with Google TV |
| Headphone buttons (2026-12-18): wired and Bluetooth headphones' (and keyboards' and remotes') Play/Pause, Play, Pause, Next, Previous in the player: play and pause as the on-screen button ("Live channels cannot be paused" on live TV); Next / Previous change channel on live TV; Next goes to the next episode on a series; nothing on a movie; the controls come back | device + screens | ✅ | ⬜ | ✅ | **Not in the mockup**. PC: Windows' media controls (mpv's own stay off). Android: a Media3 media session, plus the media keys. Samsung: MediaTrackNext / MediaTrackPrevious registered; not tried on a TV. None tried with real headphones yet |
| Player controls hide after 4 s of playing (2026-12-18), on every version; any key, touch or mouse move brings them back | screens | ✅ | ✅ | ✅ | **Not in the mockup** (it hides after 5 s) |
| Holding OK on a tile: menu with Add to / Remove from my list, Remove from Continue watching | device + screens | — | ⬜ | ⬜ | TVs' way to the PC's tile buttons. Android phone: long press. Android phone: long press opens the menu (built); holding OK comes with Google TV |
| **Settings** | | | | | |
| Playback settings (skip intro automatically, audio, subtitles) | brain + screens | ✅ | ⬜ | ✅ | |
| Clear watch history, clear skip marks | brain + screens | ✅ | ⬜ | ✅ | |
| Settings › Matches on/off (2026-12-18): on by default; off means no schedule or logo downloads and no Matches in Live TV; turning it on downloads the schedule straight away | brain + screens | ✅ | ✅ | ✅ | **Not in the mockup**. Design: `docs/matches.md` |
| Export / Import settings file | brain + device | ✅ | ⬜ | ✅ | Samsung: USB stick, if allowed. Android: the system file picker |
| Account and sync (2026-12-19): an IPTViewer account (email and password, Firebase) syncs My list, favourite channels, watch history and positions, skip marks and settings across the person's devices; Settings › Account: Sync across devices, Signed in as, Last synced, Sync now, Sign out of sync. The providers' names, addresses and usernames sync too: on a first start, "Sign in to your IPTViewer account" under Sign in brings them, each marked "Enter password", and only the password is typed | brain + screens + device | ✅ | ✅ | ✅ | **Not in the mockup**. The IPTV password is never synced. Design: `docs/account-sync.md` |
| **Device only** | | | | | |
| Own window buttons, drag, resize, any window shape | device | ✅ | — | — | PC only |
| Mouse: hover arrows, wheel, drag, click video, right-click Paste | device | ✅ | — | ✅ | PC. Android (2026-12-18): hover arrows on rows, the wheel, hover highlighting with the tile buttons, a click on the video shows and hides the controls (moving the mouse over it shows them), right-click Paste in fields |
| Copy and paste in fields | device | ✅ | — | ✅ | Android: the system text menu |
| Back on Home: "Press Back again to exit" | device | — | ⬜ | ✅ | |
| Phone layout (bottom bar) | screens | — | — | ✅ | |
| Foldable layout (2026-12-18): on an open foldable or any window 600 dp wide or more, the side bar takes the bottom bar's place; the Home header drops its logo, which the side bar shows | screens | — | — | ✅ | **Not in the mockup**. Replaced the same day by the PC layout: on any window 600 dp wide or more (an open foldable, a tablet, a phone held sideways) Android shows the PC's top bar and screens, zoomed to fit (never under 0.66); no side bar or bottom bar. The upright phone keeps the phone layout |
| Tablet layout (2026-12-18): the same wide layout on tablets, upright and sideways; the detail page puts the poster in a column at the left | screens | — | — | ✅ | **Not in the mockup**. The PC layout, as the row above. Live TV leaves out the preview column under 1000 dp wide (a tap then plays); the clock shows the time only under 900 dp; a window taller than wide stacks the movie and series page |
| Half-folded layout (2026-12-18): a foldable stood half-open shows the video in the top half and the player buttons in the bottom half; nothing is drawn under a fold down the screen (book posture) | screens + device | — | — | ✅ | **Not in the mockup** |
| Text size setting (Small / Medium / Large), shared by the apps' settings | brain + screens | ✅ | ✅ | ✅ | **Not in the mockup** |
