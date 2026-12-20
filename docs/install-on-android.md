# Putting IPTViewer on an Android phone or tablet

IPTViewer is not in the Play Store. You put it on your phone yourself from one file,
`IPTViewer.apk`. It takes about five minutes the first time, and a minute for updates.

Works on Android phones, foldables and tablets with **Android 7 or newer** (almost every phone
from 2017 on). Google TV comes later, with the same file.

## What you need

- The phone, connected to the internet.
- The file `IPTViewer.apk`.
- Your IPTV provider's **address**, **username** and **password** (the ones your provider
  gave you). You type them in the app itself, on the phone.

## Step 1: Copy IPTViewer.apk to the phone

Use whichever way is easiest for you:

- **With a cable:** plug the phone into the PC. On the phone, if it asks what the USB
  connection is for, choose **File transfer**. On the PC, open the phone in File Explorer and
  drag `IPTViewer.apk` into its **Download** folder.
- **By Google Drive or email to yourself:** put the file in your Drive, or attach it to an
  email to yourself, then open it on the phone and choose **Download**.

## Step 2: Install it

1. On the phone, open the **Files** app (on some phones **My Files**), then **Downloads**.
2. Tap **IPTViewer.apk**.
3. The first time, the phone says something like *"For your security, your phone is not
   allowed to install unknown apps from this source."* Tap **Settings**, switch on
   **Allow from this source**, then press **Back**. This only allows the app you opened the
   file with (Files, Drive or Gmail) to install apps; you can switch it off again afterwards.
4. The phone asks *"Do you want to install this app?"* Tap **Install**.
5. **Google Play Protect** may say the app is unknown, or offer to **scan** it. Tap
   **Install anyway** (on some phones **More details**, then **Install anyway**). If it offers
   to send the app to Google for a scan, you can choose **Don't send**. It says this because
   the app does not come from the Play Store, not because something is wrong with it.
6. When it says **App installed**, tap **Open**.

IPTViewer now has its own icon with your other apps.

## Step 3: Sign in

1. The app opens on **Sign in to your provider**.
2. **Name**: any name you like, for example *Home*. You can leave it empty.
3. **Provider address**, **Username**, **Password**: as your provider gave them. **Show**
   lets you check the password as you type it.
4. Tap **Sign in**. The app asks your provider about the account. If something is wrong it
   says so under the form: the provider did not accept the username and password, or could
   not be reached (check the address and the internet connection).
5. **Getting your catalogue** follows: the channels, movies and series are read once. This
   takes from a few seconds to a minute or two, depending on your provider. Keep the app open
   until Home appears.

Your login stays on the phone, locked with Android's own keystore. It is never sent anywhere
but to your provider.

From then on the app opens straight on Home. The catalogue is refreshed by itself in the
background each time you open the app, and again once a day if you leave it open; you can keep
browsing meanwhile. The round arrows button at the top, next to the profile circle, refreshes
it at once (so does **Settings › Refresh catalogue now**): the arrows turn while it works, then
a tick shows with "Catalogue updated", or a warning sign if the provider could not be reached;
your saved catalogue stays either way.

## Several providers

Profile circle (top right) › **Switch provider** shows **Choose a provider**: open one, **Edit**
it (leave the password empty to keep the saved one), **Remove** it (its lists and history go
too), or **Add provider**. Each provider keeps its own lists, history, My list and favourites.

## Updating to a new version

Copy the new `IPTViewer.apk` to the phone and install it the same way (step 1 and 2). The
phone asks *"Do you want to update this app?"*: tap **Update**. Your providers, login, history,
My list, favourites and settings stay.

If the phone says **App not installed** or that the package **conflicts with an existing
package**, the new file was made on a different PC than the old one. Use **Settings › Export
settings** in the old app first, uninstall it, install the new one, sign in again and
**Settings › Import settings**.

## Moving your settings to another phone

**Settings › Export settings** saves `IPTViewer-settings.json` where you choose (the phone,
Google Drive, …). On the other phone, after signing in to the same provider, **Settings ›
Import settings**, choose the file, check the lines it shows and press **Import settings**
again. It carries My list, favourite channels, where you stopped watching, skip marks and the
settings. It never holds your password.

## If something goes wrong

- **"No internet" at the top:** the phone lost its connection. Your saved catalogue still
  works for browsing; playing needs the connection back.
- **"This stream isn't playing":** tap **Try again**, or **Try another version** when the
  channel or movie has more than one.
- **"This phone cannot play this video's picture (HEVC)":** the phone has no decoder for that
  kind of video. Try another version of the channel or movie.
- **"This phone cannot play this video's sound":** the picture plays without sound because
  the phone cannot decode that sound track (often AC3 / Dolby). Try another version, or the
  player's **Settings › Audio and subtitles** to pick another track.
- **"Your account has expired":** renew it with your provider, then tap **Try again**.
