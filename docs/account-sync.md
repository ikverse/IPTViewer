# Account and sync

An IPTViewer account lets one person keep the same lists on all their devices: the PC, the
phone, Google TV and the Samsung TV. **Not in the mockup** (added 2026-12-19). The PC, the
Samsung TV and Android have it, and all three send exactly the same documents.

## What syncs and what does not

| Syncs | Never syncs |
|---|---|
| The providers: name, address and username (2026-12-19), and the IPTV password (2026-12-20), at the user's request | |
| My list (movies and series) | |
| Favourite channels | The catalogue (each device downloads it from the provider) |
| Watch positions, Continue watching, the last episode of each series | Posters, frames, team logos |
| Skip intro / outro marks | Recently watched channels |
| Settings (text size, Matches, skip intro automatically, audio, subtitles) | |
| Removals: a title taken off My list, a position or a history cleared, marks cleared | |

Since 2026-12-20, at the user's request, the IPTV password syncs too: it is typed on one
device and every other device gets it, into its own safe store (Windows' credential store,
the Android Keystore, the TV's login storage). In the account it is plain text inside the
providers document, protected by the Firestore rule (only the signed-in account reads it)
and by Google's own encryption of stored data; the owner of the Firebase project can see it
in the console. It is never in an address or a log, and never in any other document.

## First start

Sign in has a second button under the form, "Sign in to your IPTViewer account", while the
device has no provider and no account. After signing in, the account's providers join the
list, already signed in with their passwords, and the providers screen shows. Opening one
opens it, with nothing to type. A provider whose password the account does not have (saved
by an app from before 2026-12-20, and not changed since) is marked "Enter password":
opening it shows Sign in filled in with its name, address and username, and the cursor in
the password.

## The service

- **Firebase, free Spark plan.** Project `iptviewer-45da4`. It is owned by a Google account
  made only for it. Firestore database `(default)`, location `eur3`.
- **Sign-in:** Firebase's own email-and-password accounts. Nobody signs in with Google.
- **The apps use Firebase over HTTPS (REST)**, with no Firebase SDK. The shared core
  (`core/src/cloud.rs`) builds every request and reads every answer. Each app only sends
  them:
  - sign in: `identitytoolkit … accounts:signInWithPassword`;
  - create: `accounts:signUp`;
  - reset email: `accounts:sendOobCode`, type `PASSWORD_RESET`;
  - renew: `securetoken … v1/token`;
  - documents: Firestore `GET` and `PATCH`.
- **Firestore rule:** `/users/{uid}/**` can be read and written only by that signed-in
  account; everything else is refused. Checked on 2026-12-19: a request with no sign-in is
  refused (403).
- The project ID and web key are in the core. They name the project, as in every Firebase
  app. They are not secrets: the rule is what protects the data.

## Documents

Under `users/{uid}/sync/`. Each document has one text field, `data`, holding the core's sync
text (`core/src/sync.rs`, format "IPTViewer sync", version 1):

- `providers`: format "IPTViewer providers". One entry per provider: name, address,
  username, password (2026-12-20; left out when the device has none), the time of its last
  change, and whether it was removed. A new username or password is a change. The newest
  entry per name wins; at the same time, the entry with a password wins, so an app from
  before passwords synced cannot wipe one. A removal clears the password. A provider
  removed (or renamed away from) on one device leaves the list on the others; its lists
  stay on those devices. A newer login from the account replaces a device's saved one; a
  provider with no password on a device takes a newer address or username.
- `settings`: the shared settings only.
- `p-<16 hex>`: one per provider, named by a short hash of the **provider's name**
  (`cloud::provider_doc`). It holds that provider's lists, positions, marks and removals.
  Providers are matched by name, as Settings › Import does. A provider called "Home" on the
  PC and "Home" on the TV share one document.

Firestore keeps at most 1 MiB in a document. The app refuses to save more than 900 kB, and
the log says so. A normal library is far smaller.

## How a sync works

1. Each document's local data is taken from the device's library.
2. The saved document is read (with its update time), or found missing.
3. The two are merged by the core (`sync::merge`):
   - the newest change wins, item by item;
   - a removal beats an older add;
   - favourites keep the first time they were added.

   The merge gives the same result whichever side is "local".
4. If the merged data differs from what was read, it is saved on one condition: nobody has
   saved the document since it was read (`currentDocument.updateTime`, or `exists=false`
   for a new one). If another device saved first, the app reads, merges and saves once more.
5. The merged data is added to the device's library (`merge_sync`). Anything changed on the
   device meanwhile is kept and goes up with the next sync.

### When

- right after signing in;
- on opening a provider;
- within a minute after a change (My list, a favourite, a position, marks, a setting,
  clearing, an import);
- every 5 minutes while the app runs;
- Settings › Sync now.

One sync runs at a time. A request made while one runs starts another when it ends.

### Passes

- Firebase gives a short-lived pass (about an hour) and a long-lived one.
- The short-lived pass is kept in memory only.
- The long-lived pass is kept in the device's safe store:
  - PC: Windows' Credential Manager, entry `IPTViewer/account`: user name = the email;
    secret = account id + long-lived pass.
  - Samsung TV: the login storage (Key Manager), entry `account`.
  - Android: the Keystore-encrypted login store, entry `account`.
- On the TV and Android the brain builds every request and reads every answer
  (`core-brain/src/account.rs`: `syncStart` / `syncAnswer`); the app only sends them.
- The account password is never saved. It is sent once, to sign in or create the account,
  and then dropped. It is masked in the log, as are the passes and the email.
- When the long-lived pass stops working (the password was changed, or the account was
  turned off), the app forgets the account. It then says: "You were signed out of sync.
  Sign in again."

## The screens (PC)

- **Settings › Account** is the first group.
  - Signed out: "Sync across devices" · "Off" opens the account screen.
  - Signed in:
    - "Signed in as" · the email;
    - the last sync ("Last synced today at 21:04", "Syncing…", "Couldn't sync");
    - Sync now;
    - Sign out of sync, which asks for a second press ("Press again to sign out").
- **The account screen** has the Sign in look:
  - title "IPTViewer account";
  - "Sync My list, watch history, skip marks and settings across your devices.";
  - Email and Password fields;
  - Sign in, Create account and Back;
  - Forgot password?;
  - a line under the fields for an error, or for "the reset email is on its way";
  - the right-click Paste / Copy / Cut / Select all menu, as on Sign in.

  Esc or Back returns to Settings. The password is emptied once it is handed over, and
  whenever the screen is left.
- **Checks before anything is sent:**
  - an email is needed, and it must look like one;
  - the password must have at least 8 characters.
- **Messages:**

  | When | Message |
  |---|---|
  | Wrong email or password | "Wrong email or password." |
  | Email already used | "An account with this email already exists. Sign in instead." |
  | Too many tries | "Too many tries. Wait a few minutes, then try again." |
  | New accounts turned off | "New accounts are turned off for IPTViewer." |
  | No connection | "Couldn't reach the account service. Check your internet connection." |
  | Forgot password? | Always "If an account uses this email, a link to reset its password is on its way.", so the app never tells which emails have accounts |

- Signing out of sync keeps every list on the device. Only the saved pass goes.

## Limits

- Email addresses are not verified.
- Once the family's accounts exist, new accounts can be turned off in the Firebase console:
  Authentication › Settings › User actions. The app then says "New accounts are turned off
  for IPTViewer."
- The free plan allows 50,000 document reads and 20,000 writes a day. A family's syncs every
  5 minutes use a small part of that.
- Two devices that change the same item within the same millisecond: the core picks one
  the same way on both devices, so they still agree.

## Tests

- `core/src/cloud.rs`: the requests, the answers and the error words.
- `core/src/sync.rs` and `core/src/library.rs`: the merge, removals, and older libraries.
- `pc/crates/app/tests/cloud.rs`: two headless PCs against a made-up Firebase on
  127.0.0.1. It covers:
  - create an account; the wrong-password and email-used messages;
  - My list, a removal and a setting travelling between the two PCs;
  - a save another device overtook;
  - Sign out of sync;
  - no account password or pass in anything shown or logged;
  - the IPTV password only in the providers document, and a new PC getting the provider
    signed in (2026-12-20).

  Tests never reach the real project.
- `pc/crates/ui/tests/focus.rs` › `account_screen`: the keys, the checks, Back, and the
  Settings rows.
- `core-brain/tests/account.rs` and `samsung/core-wasm/tests/brain.mjs`: the brain's
  account calls.
- `samsung/app/tests/walk.mjs account`: the TV app against a made-up Firebase: the first
  start, the account screen, the provider arriving signed in, and its password only in the
  providers document.
- Android `ServicesTest` › `theAccountSyncsProvidersWithTheirPasswordsAndTheLists`: two
  phones against a made-up Firebase; the provider arrives signed in and opens with nothing
  typed, My list follows, and the provider's password goes only into the providers document.
