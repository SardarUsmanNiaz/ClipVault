<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/icon-dark.svg">
  <img src="assets/icon.svg" width="96" alt="">
</picture>

# ClipVault

**Your clipboard, with a memory.**

Everything you copy on Windows, ready to find and paste again.<br>
Fast, private and entirely on your PC.

![Windows 11](https://img.shields.io/badge/Windows-11-0b7f90?style=flat-square)
![Made with Rust](https://img.shields.io/badge/made_with-Rust-0b7f90?style=flat-square)
![No cloud](https://img.shields.io/badge/cloud-none-0b7f90?style=flat-square)
![Early version](https://img.shields.io/badge/status-early_version-c2660c?style=flat-square)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/dark-code.png">
  <img src="assets/screenshots/light-code.png" width="860" alt="ClipVault showing a list of copied items on the left and a preview of the selected code on the right">
</picture>

**<kbd>Win</kbd> + <kbd>Alt</kbd> + <kbd>V</kbd>** &nbsp;→&nbsp; type a word you remember &nbsp;→&nbsp; **<kbd>Enter</kbd>**

</div>

## Why you'll like it

<table>
  <tr>
    <td width="33%" valign="top">⚡ <b>Instant</b><br>The window opens in a blink, and results appear as you type.</td>
    <td width="33%" valign="top">🔒 <b>Private</b><br>Your history is encrypted and never leaves your PC. No account, no cloud.</td>
    <td width="33%" valign="top">🔑 <b>Careful with passwords</b><br>Copies that password managers mark as private are never saved. You can exclude any app, or pause saving.</td>
  </tr>
  <tr>
    <td valign="top">🖼️ <b>More than text</b><br>Keeps text, links, code, images and files, with a preview of each.</td>
    <td valign="top">✨ <b>Pastes your way</b><br>With the original formatting, or as plain text.</td>
    <td valign="top">📌 <b>Forgiving</b><br>Pin what matters, and undo a delete you didn't mean.</td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/dark-search.png" alt="Searching for chrome shows only the links copied from Google Chrome"></td>
    <td width="50%"><img src="assets/screenshots/light-image.png" alt="A copied image shown in the preview, in light mode"></td>
  </tr>
  <tr>
    <td align="center"><b>Search by what you remember</b><br>A word, or the app it came from</td>
    <td align="center"><b>See it before you paste it</b><br>In dark or light, matching Windows</td>
  </tr>
</table>

## Light on your PC

ClipVault sleeps until you copy something. Measured on one Windows 11 PC:

| What | Result |
|---|---|
| Opening the window | **30–40 ms** |
| Searching 50,000 items | **under 2 ms** |
| Processor time while idle | **0 ms** over 10 seconds |
| Memory | **about 5 MB** waiting, up to 14 MB while open |

## Get started

1. **[Download ClipVault-Setup.exe](https://github.com/SardarUsmanNiaz/ClipVault/releases/latest/download/ClipVault-Setup.exe)**
   and open it. It doesn't need an administrator.
2. Copy a few things.
3. Press <kbd>Win</kbd> + <kbd>Alt</kbd> + <kbd>V</kbd>.

> [!NOTE]
> The installer isn't signed yet, so Windows may say it "protected your PC". If
> you downloaded it from this page, choose **More info**, then **Run anyway**.

To update, install the new version over the old one. To remove ClipVault, use
Windows Settings. It keeps your history unless you choose to delete it.

## Shortcuts

| Key | What it does |
|---|---|
| <kbd>Win</kbd> + <kbd>Alt</kbd> + <kbd>V</kbd> | Open or close ClipVault. You can change it in Settings |
| <kbd>Enter</kbd> | Paste |
| <kbd>Shift</kbd> + <kbd>Enter</kbd> | Paste as plain text |
| <kbd>Ctrl</kbd> + <kbd>1</kbd> … <kbd>9</kbd> | Paste that item |
| <kbd>Ctrl</kbd> + <kbd>C</kbd> | Copy without pasting |
| <kbd>Ctrl</kbd> + <kbd>P</kbd> | Pin or unpin |
| <kbd>Ctrl</kbd> + <kbd>Delete</kbd> | Delete, with a chance to undo |
| <kbd>Tab</kbd> | Next filter |
| <kbd>Ctrl</kbd> + <kbd>,</kbd> | Settings |
| <kbd>Esc</kbd> | Clear the search, then close |

## Search tricks

ClipVault finds every word you type, in any order. To narrow it down, add:

| Type | To find |
|---|---|
| `app:chrome` | Items copied from Chrome |
| `type:link` | Links. Also `text`, `code`, `image` and `file` |
| `is:pinned` | Pinned items |
| `"exact words"` | Those words together |

## Your privacy

- **What is never saved:** copies marked as private, copies from apps you
  exclude, and anything you copy while ClipVault is paused.
- **What protects it:** the history is encrypted with a key that Windows ties to
  your account on this PC.
- **What it can't protect against:** other programs running under your Windows
  account could still read it.
- **How long it's kept:** one year, unless you choose otherwise. Pinned items
  stay until you delete them.
- **Where it is:** `%LOCALAPPDATA%\ClipVault`. A copy of that folder is not a
  backup, because it can't be opened on another PC.

## Good to know

- Windows doesn't let normal apps paste into apps that run as administrator.
  ClipVault copies the item instead, and asks you to press
  <kbd>Ctrl</kbd> + <kbd>V</kbd>.
- Windows doesn't always say which app something came from. When ClipVault is
  guessing, it says "Probably".
- This is an early version. If something goes wrong,
  [open an issue](https://github.com/SardarUsmanNiaz/ClipVault/issues), but
  leave out anything private you copied.

<details>
<summary><b>For developers</b></summary>

<br>

You need [Rust](https://rustup.rs) and the
[Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with a Windows SDK. The installer also needs
[Inno Setup](https://jrsoftware.org/isinfo.php) 6.7 or newer.

```powershell
cargo run                                 # start it
cargo test                                # every test
cargo run --release --example speed       # measures a history of 50,000 items
.\installer\build.ps1                     # makes ClipVault-Setup.exe
.\installer\test.ps1                      # installs, updates and removes a test copy
```

The clipboard tests create a private clipboard, so they don't touch yours.

To try the interface with made-up history, next to your normal ClipVault:

```powershell
cargo run --example demo_history -- demo
$env:CLIPVAULT_DATA = "demo"
cargo run
```

While it runs, the demo copy also saves what you copy, in the `demo` folder.

| Folder | What's in it |
|---|---|
| `src` | Clipboard, storage, encryption, search and the app itself |
| `ui` | The interface |
| `tests` | Clipboard and storage tests |
| `examples` | Demo history and the speed check |
| `installer` | The installer and its test |

</details>

---

<div align="center">

[MIT licence](LICENSE) · The interface is made with [Slint](https://slint.dev).

</div>
