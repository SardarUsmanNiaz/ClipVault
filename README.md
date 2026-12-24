<div align="center">

<h1>Pastejay Clipboard Manager</h1>

<p><img src="assets/readme/banner.png" width="100%" alt="Pastejay. Find anything you copied. Paste it again."></p>

<p>
<a href="../../releases/latest/download/Pastejay-Setup.exe">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/download-dark.png">
  <img src="assets/readme/download.png" width="270" alt="Download Pastejay for Windows">
</picture>
</a>
</p>

Free and open source · Windows 11 · 8 MB · No account

</div>

<br>

You copy something. You copy something else. The first one is gone.

**Not with Pastejay.** It's a clipboard manager for Windows that remembers what
you copy, so you can bring back yesterday's link, last week's screenshot or that
one line from an email. Press a shortcut, type any word you remember, and paste.

<img src="assets/readme/demo.gif" width="100%" alt="Opening Pastejay, typing the word travel to find an email, and pressing Enter to paste it">

<br>

<table>
  <tr>
    <td width="52%"><img src="assets/readme/search.png" alt="Searching for travel finds an email that has the word in the middle"></td>
    <td>
      <h3>One word is enough</h3>
      Remember any word from it, or just the app it came from. Pastejay looks
      through everything while you type.
    </td>
  </tr>
  <tr>
    <td>
      <h3>See it before you paste it</h3>
      Text, links, code, images and files, each with a preview. Paste with the
      original formatting, or as plain text. Pin the things you use every day.
    </td>
    <td><img src="assets/readme/preview.png" alt="The preview of a copied image, in light mode"></td>
  </tr>
  <tr>
    <td><img src="assets/readme/privacy.png" alt="The privacy settings, with a list of apps that are never saved"></td>
    <td>
      <h3>Your secrets stay secret</h3>
      Your history is encrypted and never leaves your PC. Copies that password
      managers mark as private are never saved, and you can leave out any app.
    </td>
  </tr>
</table>

## Doesn't Windows already do this?

A little. <kbd>Win</kbd> + <kbd>V</kbd> is handy for the last few things you
copied. Pastejay is for everything before that. You can use both, or let Pastejay
take over <kbd>Win</kbd> + <kbd>V</kbd>.

| | Windows clipboard history | Pastejay |
|---|---|---|
| **How much it keeps** | 25 items | Everything from the last year, or forever |
| **After a restart** | Only pinned items are left | Everything is still there |
| **What it keeps** | Text, HTML and bitmaps | Text, links, code, images and files |
| **Largest item** | 4 MB | 20 MB of text, and even larger images |

<sub>Windows limits are from <a href="https://support.microsoft.com/en-us/windows/apps/using-the-clipboard">Microsoft's support page</a>.</sub>

## You won't notice it's running

<table>
  <tr align="center">
    <td width="220"><h3>40 ms</h3>to open</td>
    <td width="220"><h3>2 ms</h3>to search 50,000 items</td>
    <td width="220"><h3>10 MB</h3>of memory while waiting</td>
    <td width="220"><h3>0%</h3>processor use while idle</td>
  </tr>
</table>

<sub>Measured on one Windows 11 PC. It uses up to 14 MB while its window is open.</sub>

## Get started

1. **[Download Pastejay](../../releases/latest/download/Pastejay-Setup.exe)** and
   open it. It doesn't need an administrator.
2. Copy a few things, like you always do.
3. Press <kbd>Win</kbd> + <kbd>Alt</kbd> + <kbd>V</kbd>. Pastejay also offers to use
   <kbd>Win</kbd> + <kbd>V</kbd> instead.

> [!NOTE]
> Pastejay isn't signed yet, so Windows may say it "protected your PC". If you
> downloaded it from this page, choose **More info**, then **Run anyway**.

### Shortcuts worth knowing

| Press | To |
|---|---|
| <kbd>Win</kbd> + <kbd>Alt</kbd> + <kbd>V</kbd> | Open Pastejay. In Settings, you can choose <kbd>Win</kbd> + <kbd>V</kbd> or another shortcut |
| <kbd>Enter</kbd> | Paste |
| <kbd>Shift</kbd> + <kbd>Enter</kbd> | Paste as plain text |
| <kbd>Ctrl</kbd> + <kbd>1</kbd> … <kbd>9</kbd> | Paste one of the first nine |
| <kbd>Ctrl</kbd> + <kbd>P</kbd> | Pin, so it's never cleaned up |

<details>
<summary><b>All shortcuts and search tricks</b></summary>

<br>

| Press | To |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>C</kbd> | Copy without pasting |
| <kbd>Ctrl</kbd> + <kbd>Delete</kbd> | Delete, with a chance to undo |
| <kbd>Tab</kbd> | Go to the next filter |
| <kbd>Ctrl</kbd> + <kbd>,</kbd> | Open Settings |
| <kbd>Esc</kbd> | Clear the search, then close |

| Type | To find |
|---|---|
| `app:chrome` | Items copied from Chrome |
| `type:link` | Links. Also `text`, `code`, `image` and `file` |
| `is:pinned` | Pinned items |
| `"exact words"` | Those words together |

</details>

## Questions

<details>
<summary><b>Where is my history, and who can read it?</b></summary>

<br>

It's in `%LOCALAPPDATA%\Pastejay`, encrypted with a key that Windows ties to your
account on this PC. Nothing is ever sent anywhere.

Encryption can't protect it from other programs that run under your own Windows
account. And because the key belongs to this PC, a copy of the folder is not a
backup.

</details>

<details>
<summary><b>What happens when Pastejay takes over Win + V?</b></summary>

<br>

Windows keeps that shortcut for itself, so Pastejay adds it to a Windows setting
for your account (`DisabledHotkeys`). Windows reads that when you sign in, so you
may have to sign out and back in once.

From then on, <kbd>Win</kbd> + <kbd>V</kbd> only works while Pastejay is running.
Windows gets it back at the next sign-in after you choose another shortcut or
remove Pastejay.

</details>

<details>
<summary><b>How do I update or remove it?</b></summary>

<br>

To update, install the new version over the old one. To remove it, use Windows
Settings. Your history is kept unless you choose to delete it.

</details>

<details>
<summary><b>Why didn't it paste into my app?</b></summary>

<br>

Windows doesn't let normal apps paste into apps that run as administrator.
Pastejay copies the item instead, and asks you to press <kbd>Ctrl</kbd> +
<kbd>V</kbd>.

</details>

<details>
<summary><b>Why does it say "Probably" before an app's name?</b></summary>

<br>

Windows doesn't always say which app something came from. When Pastejay is
guessing, it tells you.

</details>

<details>
<summary><b>Wasn't this called ClipVault?</b></summary>

<br>

Yes, in version 0.1.0. Many other apps have that name, so it got its own. The
Pastejay installer replaces ClipVault and brings your history along.

And why a jay? Jays hide food in many places and come back for it later. Pastejay
does that with everything you copy.

</details>

Something else? [Open an issue](../../issues), but leave out anything private you
copied. This is an early version, so it really helps.

## Build it yourself

Pastejay is written in [Rust](https://rustup.rs), with an interface made in
[Slint](https://slint.dev). You also need the
[Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with a Windows SDK, and [Inno Setup](https://jrsoftware.org/isinfo.php) 6.7 or
newer for the installer.

```powershell
cargo run                              # start it
cargo test                             # run every test
cargo run --release --example speed    # measure a history of 50,000 items
.\installer\build.ps1                  # make Pastejay-Setup.exe
.\installer\test.ps1                   # install, update and remove a test copy
```

<details>
<summary><b>Try it with made-up history</b></summary>

<br>

This runs next to your normal Pastejay and doesn't touch its history:

```powershell
cargo run --example demo_history -- demo
$env:PASTEJAY_DATA = "demo"
cargo run
```

While it runs, it also saves what you copy, in the `demo` folder. The clipboard
tests use a private clipboard, so they never touch yours.

</details>

<br>

<div align="center">

<img src="assets/icon.svg" width="56" alt="">

[MIT licence](LICENSE) · Made by [Sardar Usman Niaz](https://github.com/SardarUsmanNiaz)

</div>
