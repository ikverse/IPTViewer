# Putting IPTViewer on an LG TV

IPTViewer is not in LG's app store. You put it on your TV yourself with
**IPTViewer Installer**, a small program for a Windows PC (the same one as for Samsung TVs).

Works on LG TVs (webOS) from **2020 and newer**.

> This installer was built on 2026-12-23 and has not been tried on an LG TV yet. If a step
> does not go as written here, note what the installer says.

## What you need

- The TV and its remote.
- A Windows 10 or 11 PC on the **same Wi-Fi** (or home network) as the TV.
- An **LG developer account**. It is free: make one at `webostv.developer.lge.com`
  (Sign in › Create account). LG asks for it before a TV accepts apps from outside its store.
- `IPTViewerInstaller.exe`.

The first time you open it, Windows may say *"Windows protected your PC"*: the installer is not
signed by Microsoft. Click **More info**, then **Run anyway**.

The installer uses Windows' own **OpenSSH Client** to talk to the TV. Windows 10 and 11 have
it already. If the installer says it is missing: **Settings › System › Optional features ›
Add a feature › OpenSSH Client**.

![The first screen: which TV do you have?](images/installer/choose.png)

Click **LG TV** (or use the arrow keys and Enter), then **Start**. The installer asks this every
time it opens; **Back** on the next screen returns to it.

![The LG steps](images/installer-lg/0-welcome.png)

## Step 1: Turn on Developer Mode on the TV

You do this once per TV.

1. On the TV, open the **LG Content Store** (Apps) and search for **Developer Mode**. Install
   it and open it.
2. Sign in with your LG developer account. You type it on the TV; the installer never sees it.
3. Switch **Dev Mode Status** to **On**. The TV restarts.
4. Open **Developer Mode** again and switch **Key Server** to **On**.

Leave the Developer Mode app open: it shows the TV's address and a **Passphrase** you need in
step 3.

![Step 1 in the installer](images/installer-lg/1-devmode.png)

Then click **Done, Key Server is on**.

## Step 2: Pick your TV

The installer looks for LG TVs on your Wi-Fi and lists them. Each one shows whether it is
ready:

| What it says | What to do |
|---|---|
| **Ready** | Click it. |
| **Developer mode is off** | Do step 1 on that TV. |
| **Key Server is off** | Open the Developer Mode app on the TV and switch Key Server on. |

If your TV is not listed, make sure it is on and on the same Wi-Fi, then click **Search
again**. You can also type the TV's address yourself: the Developer Mode app shows it.

![Step 2: the TVs on the Wi-Fi](images/installer-lg/2b-found.png)

A TV this PC has set up before opens a short screen instead of steps 3 and 4, with **Install
IPTViewer**, **Extend developer mode** and **Pick another TV**.

![A TV that is already set up](images/installer-lg/7-known-tv.png)

## Step 3: Type the passphrase (first time only)

Type the 6-character **Passphrase** the Developer Mode app shows, exactly as written (capital
and small letters matter). The installer uses it once to unlock the TV's key, and keeps the
key on this PC in `%APPDATA%\IPTViewer Installer\lg`. You won't be asked again for this TV,
unless its address changes or the TV makes a new key.

![Step 3: the passphrase](images/installer-lg/3a-passphrase.png)

## Step 4: Install

The installer sends the app to the TV and installs it. Keep the TV on until it finishes.

![Step 4: installing](images/installer-lg/4-installing.png)

## Step 5: Done

IPTViewer is now among the TV's apps. Click **Open it on the TV**, or open it with the
remote. Sign in with your IPTV provider's details, as on the PC.

![Done](images/installer-lg/5a-done.png)

## Developer mode runs out

This is the one thing that is different from a Samsung TV. LG's developer mode is a session
with a clock: the Developer Mode app shows the time left. **Extend it before it reaches
zero**, either way:

- in the Developer Mode app on the TV, press **Extend Session Time**; or
- run the installer, pick the TV and click **Extend developer mode**.

If the session runs out, LG may remove IPTViewer from the TV. Then switch Dev Mode on again
and run the installer again. The app's saved sign-in, lists and watch positions go with it:
an **IPTViewer account** (Settings in the app) keeps your lists, history and settings and
brings them back.

## Updating

Run the newer `IPTViewerInstaller.exe`, choose **LG TV** and pick the TV again. No passphrase is needed.

## When something goes wrong

The installer says what stopped it and what to do. The common cases:

| What happened | What helps |
|---|---|
| The TV is not found or does not answer | The TV is off, asleep, or on another network. Type its address. |
| The TV did not let this PC in | Dev Mode must be **On** and **Key Server** must be **On** in the Developer Mode app. If the passphrase on the TV changed, the installer asks for it again. |
| The passphrase was not accepted | Type it exactly as the TV shows it. |
| OpenSSH Client is missing | Add it in Windows (see "What you need"). |
| The TV refused the app | Developer mode may have run out: open the Developer Mode app and check its clock. |

## For developers

Building the installer: in `pc/`, `cargo build --release -p iptviewer-installer`, or
`pc\build-release.ps1 -Installer`. It makes both TV apps first (here `npm run package` in `lg/`,
which gives `lg/dist/IPTViewer-LG.ipk`) and carries them. The result is `IPTViewerInstaller.exe`.
The LG steps are in `installer/pc/src/lg.rs`, how it talks to the TV in `installer/core/src/lg.rs`. LG's own tools (`ares-install` from
`@webos-tools/cli`) install the same `.ipk` by hand.
