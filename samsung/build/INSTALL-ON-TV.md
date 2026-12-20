# Putting IPTViewer on your Samsung TV

> **For family and other users, use IPTViewer Installer instead:** no Tizen Studio, five steps.
> Its guide is `docs/install-on-samsung-tv.md`. This page is the developer route, with Samsung's
> own tools.

These are steps you do yourself, once. After that, step 4 and step 5 are all you need for each
new version. Your Samsung account sign-in and the certificate password are typed only by you,
in Samsung's own windows; nothing here asks for them.

The TV and this PC must be on the same home network.

Written 2026-12-15 from Samsung's pages (developer.samsung.com/smarttv, "Installing TV SDK",
"Creating Certificates", "TV Device", "Command Line Interface"). Some details could not be
confirmed there and are marked **(check)**.

---

## 1. Install Samsung's tools on the PC (once)

You need Java 8 or newer; Java 17 is already on this PC.

1. Open Samsung's guide: https://developer.samsung.com/smarttv/develop/getting-started/setting-up-sdk/installing-tv-sdk.html
   and follow its **Download** link to the Tizen Studio installer (the page points to
   `download.tizen.org/sdk/Installer/`). Choose the Windows 64-bit installer.
2. Run the installer and keep the suggested install folder, or note the one you choose
   **(check: usually `C:\tizen-studio`)**. It needs about 6 GB of disk.
3. When it finishes, the **Package Manager** opens (if not: `<install folder>\package-manager\package-manager.exe`).
   - On the **Main SDK** tab, make sure the **Tizen SDK tools** are installed, including **Web CLI**.
   - On the **Extension SDK** tab, click **install** next to **TV Extensions** (the newest) and
     next to **Samsung Certificate Extension** (version 2.0.73 or newer; older ones can no
     longer make certificates). Accept the licences.

If Tizen Studio is not in `C:\tizen-studio`, tell the packaging step where it is (in
PowerShell, before step 4):

```powershell
$env:TIZEN_STUDIO = "D:\tizen-studio"
```

## 2. Turn on developer mode on the TV (once)

1. Find this PC's address on your home network:

   ```powershell
   (Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.PrefixOrigin -eq 'Dhcp' }).IPAddress
   ```

2. On the TV: open **Apps**, then press **1 2 3 4 5** on the remote (on newer TVs: go to
   **App Settings** in Apps first). A Developer mode window opens.
3. Switch **Developer mode** to **On**, type the PC's address from step 1, press **OK**.
4. Turn the TV fully off and on again (hold the power button until it restarts).
   **Develop Mode** now shows at the top of Apps.
5. Note the TV's address: TV **Settings > General > Network > Network Status > IP Settings**.

## 3. Make your Samsung certificate (once; again when it expires)

The TV only installs apps signed for it. The certificate files and their password stay in
Tizen Studio's own folders and a backup folder you choose, **never in the IPTViewer folder**.

1. Find the TV's **DUID**: TV **Menu > Support > Contact Samsung (or About This TV) > Unique Device ID**. Note it.
2. Start **Tizen Studio**, open **Tools > Certificate Manager**, click **+**.
3. Choose **Samsung**, then **TV**, and name the profile **IPTViewerTV**.
4. **Author certificate:** choose *Create a new author certificate*, fill in a name and a
   password (yours, type it here only), and sign in with your **Samsung account** when asked.
   Choose a backup folder **outside** the IPTViewer folder, for example
   `Documents\Samsung certificate`. Keep that backup: every update must be signed with the
   same author certificate.
5. **Distributor certificate:** choose *Create a new distributor certificate*, privilege
   **Public**, and add the TV's DUID from step 1.
6. Finish. The profile **IPTViewerTV** is now listed in the Certificate Manager.

## 4. Build and package the app (each new version)

In PowerShell, in the IPTViewer folder:

```powershell
cd samsung
```

```powershell
npm run package -- IPTViewerTV
```

This builds everything (the brain, the screens, the 2020-TV check), checks that no
certificate file is in the project, and signs the app with your profile. If Samsung's tool
asks for the certificate password, type it there. The result is `samsung\dist\IPTViewer.wgt`.

## 5. Install on the TV (each new version)

Replace `192.168.1.50` with the TV's address from step 2.5, and `C:\tizen-studio` with
your install folder if different.

1. Connect to the TV:

   ```powershell
   & "C:\tizen-studio\tools\sdb.exe" connect 192.168.1.50
   ```

2. See the TV's name in the list (the second column, for example `UE55...`); use it below:

   ```powershell
   & "C:\tizen-studio\tools\sdb.exe" devices
   ```

3. Install (from the `samsung` folder):

   ```powershell
   & "C:\tizen-studio\tools\ide\bin\tizen.bat" install -n IPTViewer.wgt -t <TV name> -- "$PWD\dist"
   ```

4. Start it from the TV's Apps, or:

   ```powershell
   & "C:\tizen-studio\tools\ide\bin\tizen.bat" run -p IPTViewer1.IPTViewer -t <TV name>
   ```

If the install is refused: in Tizen Studio open **Tools > Device Manager**, right-click the
TV and choose **Permit to install applications**, then repeat step 5.3. If the TV is not
found, check that its developer mode shows this PC's current address (step 2).

To remove the app:

```powershell
& "C:\tizen-studio\tools\ide\bin\tizen.bat" uninstall -p IPTViewer1.IPTViewer -t <TV name>
```

## Good to know

- The app stays on the TV after the PC is off. Developer mode may switch itself off after a
  TV update; turn it on again (step 2) only to install a new version.
- Samsung certificates expire; when the TV refuses an install for that reason, renew the
  distributor certificate (step 3.5) with the same author certificate, then steps 4 and 5.
- Samsung's FAQ says an app's saved data is removed when a test build is reinstalled from
  Tizen Studio **(check on the TV)**: after installing a new version you may have to sign in
  and sync again. Keep the same author certificate either way; a new one always starts empty.
