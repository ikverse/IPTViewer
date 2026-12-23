# Putting IPTViewer on a Samsung TV

IPTViewer is not in Samsung's app store. You put it on your TV yourself with
**IPTViewer Installer**, a small program for a Windows PC (the same one as for LG TVs). It takes about five minutes the
first time, and under a minute for updates.

Works on Samsung TVs from **2020 and newer**.

## What you need

- The TV and its remote.
- A Windows PC on the **same Wi-Fi** (or home network) as the TV.
- A **Samsung account**. It is free; you can make one during step 3. Samsung asks for it because
  it only lets a TV install apps signed with a certificate made for that TV.
- `IPTViewerInstaller.exe`.

The first time you open it, Windows may say *"Windows protected your PC"*: the installer is not
signed by Microsoft. Click **More info**, then **Run anyway**.

![The first screen: which TV do you have?](images/installer/choose.png)

Click **Samsung TV** (or use the arrow keys and Enter), then **Start**. The installer asks this every
time it opens; **Back** on the next screen returns to it.

![The Samsung steps](images/installer/0-welcome.png)

## Step 1: Turn on developer mode on the TV

You do this once per TV (and again only if a TV update turns it off).

1. On the TV, open **Apps**.
2. Press **1 2 3 4 5** on the remote. If your remote has no number buttons, press the **123**
   button to get the on-screen number pad. On some newer TVs, open **App Settings** inside
   Apps first, then press 1 2 3 4 5.
3. In the **Developer mode** window, switch it **On**.
4. In **Host PC IP**, type the address the installer shows in big numbers (this PC's address).
5. Press **OK**.
6. **Restart the TV**: hold the power button on the remote until the Samsung logo shows.
   Turning it off and on with a short press is not enough.

After the restart, **Develop Mode** shows at the top of Apps.

![Step 1 in the installer: the address to type on the TV](images/installer/1-devmode.png)

Then click **Done, the TV restarted**.

## Step 2: Pick your TV

The installer looks for Samsung TVs on your Wi-Fi and lists them. Each one shows whether it is
ready:

| What it says | What to do |
|---|---|
| **Ready** | Click it. |
| **Developer mode is off** | Do step 1 on that TV. |
| **Developer mode is set to …, not this PC** | Developer mode has another computer's address. Do step 1 again with this PC's address, and restart the TV. |

If your TV is not listed, make sure it is on and on the same Wi-Fi, then click **Search
again**. You can also type the TV's address yourself: on the TV, **Settings › General ›
Network › Network Status › IP Settings**.

![Step 2: the TVs on the Wi-Fi](images/installer/2b-found.png)

## Step 3: Sign in to Samsung (first time only)

Click **Sign in to Samsung**. Your browser opens **Samsung's own sign-in page**. Sign in there,
or make a free account. Your password goes only to Samsung: the installer never sees it.

When you are signed in, go back to the installer. It asks Samsung for a certificate for your TV
and keeps it on this PC, in `%APPDATA%\IPTViewer Installer`. You won't be asked again for this
TV.

For a **second TV**, the installer asks you to sign in once more so Samsung can add that TV to
the same certificate. Your other TVs keep working.

![Step 3: Samsung sign-in](images/installer/3a-signin.png)

## Step 4: Install

The installer signs the app with your certificate, sends it to the TV and installs it. Keep the
TV on until it finishes.

![Step 4: installing](images/installer/4-installing.png)

## Step 5: Done

IPTViewer is now in the TV's **Apps**. Click **Open it on the TV**, or open it from Apps with
the remote. Sign in with your IPTV provider's details, as on the PC.

![Done](images/installer/5-done.png)

## Updating

Run the newer `IPTViewerInstaller.exe`, choose **Samsung TV** and pick the TV again. No Samsung sign-in is needed.
Your saved settings, sign-in and watch positions should stay on the TV; exporting your settings
first (Settings › Export settings, to a USB stick) is a good habit until this has been checked on more TVs.

Developer mode can stay on. If a TV update turned it off, do step 1 again first.

## When something goes wrong

The installer says what stopped it and what to do. The common cases:

| The installer says | What helps |
|---|---|
| **The TV did not let this PC in** | Developer mode must be on with **this PC's** address, and the TV must be restarted after that (hold the power button). Check the PC's address did not change (step 1 shows it). |
| **The TV did not answer** | The TV is off, asleep, or on another network. |
| **An older IPTViewer is in the way** / **The TV refused the certificate** | IPTViewer is already on this TV from an earlier install with another certificate (for example from Tizen Studio). Click **Remove the old IPTViewer and install**. This clears its saved provider sign-in and watch positions, so **export your settings** in IPTViewer first (Settings › Export settings, to a USB stick) if you want to keep them. |
| **Samsung sign-in did not finish** | Sign in again: Samsung's permission only lasts a short time. If the browser page never comes back to the installer, try another browser (Edge or Chrome). |
| **Samsung's certificate service said no** | Try again in a minute. If it keeps happening, Samsung may have changed its service: get a newer installer. |
| **The new certificate is not active yet** | Wait a minute and try again; check the PC's clock is right. |

## About the certificate

- Samsung's certificate lasts about a year. When it runs out, the installer asks you to sign in
  to Samsung again before the next install. (Whether the app already on the TV keeps opening
  after that date has not been checked yet.)
- It is made for **your** TVs only and is kept on **your** PC. Keep the folder
  `%APPDATA%\IPTViewer Installer` if you move to a new PC: copy it across, and updates keep
  working without removing the app. Without it, a new certificate is made, and the TV needs the
  old IPTViewer removed once (its saved data goes with it).

## For developers

Building the installer: in `pc/`, `cargo build --release -p iptviewer-installer`. It makes both
TV apps first (here `npm run package -- --unsigned` in `samsung/`, which gives
`samsung/dist/IPTViewer-unsigned.wgt`) and carries them. The result is
`pc/target/release/IPTViewerInstaller.exe`. How it works is in `installer/core/src/lib.rs`. The
Tizen Studio route for development is still in `samsung/build/INSTALL-ON-TV.md`.
