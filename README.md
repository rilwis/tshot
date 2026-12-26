<h1><img src="docs/icon.webp" width="40" align="top" alt=""> TShot</h1>

A tiny screenshot tool for macOS and Windows. Press <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> on a Mac or <kbd>Print Screen</kbd> on Windows, drag over an area, mark it up right there on the screen, and paste it anywhere.

![TShot annotating a selected area with numbers, an arrow, text, a rectangle and pixelation](docs/screenshot.webp)

**Download:** [macOS](https://github.com/rilwis/tshot/releases/latest/download/TShot.dmg) · [Windows](https://github.com/rilwis/tshot/releases/latest/download/TShot.exe)

## Why TShot

- **Really light.** The Mac app is about 470 KB and uses around 10 MB of memory while idle. The Windows app is a single file of about 320 KB. Each one is native: Swift and AppKit on the Mac, Rust and Win32 on Windows, with no Electron and no background services.
- **The shortcut you already know.** TShot takes over <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> on a Mac, or <kbd>Print Screen</kbd> on Windows, while it is running and gives it back when you quit. The other system shortcuts keep working as usual.
- **Annotate in place.** The screen freezes and the tools appear next to your selection. There is no separate editor window to open, move or close.
- **Copied before you ask.** The image is on the clipboard as soon as you release the mouse, ready to paste into Slack, a chat or a document.
- **Small files.** On save, TShot compresses the image as PNG, JPEG, lossy WebP and lossless WebP, then keeps the smallest one.
- **Share with a link.** Press <kbd>⌘</kbd><kbd>U</kbd> to upload the image and get a link on the clipboard. Anyone with the link can see the image, and it is deleted after 7 days.
- **Sharp on any display.** Captures keep every pixel of a Retina or high-DPI display, both on the clipboard and in saved files.

As an example of the file sizes, this is a 1440 × 960 test image with annotations:

| Format | Size |
|---|---|
| JPEG | 388 KB |
| PNG | 322 KB |
| WebP, lossy | 149 KB |
| **WebP, lossless (kept)** | **62 KB** |

## Install

### macOS

You need macOS 15 or later on a Mac with Apple Silicon.

1. Download [**TShot.dmg**](https://github.com/rilwis/tshot/releases/latest/download/TShot.dmg) and open it.
2. Drag **TShot** to **Applications**, then open it from there.
3. TShot is not notarized by Apple, so macOS blocks it the first time. Click **Done**, go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to TShot. You only do this once.
4. Turn on TShot in **System Settings → Privacy & Security → Screen & System Audio Recording**, then quit TShot from the menu bar and open it again.

TShot is now in your menu bar, ready to capture.

The Mac app updates itself. It checks GitHub for a new version when it starts and then once a day. When there is one, TShot downloads it, checks its signature, then replaces itself and reopens while you are not capturing. If that fails, **Update to…** appears in the menu bar icon so you can try again.

Versions 1.2.0 and older can't update themselves to a newer version. Quit TShot, download the new version and replace the app in **Applications**.

### Windows

You need Windows 10 or later on a 64-bit Intel or AMD PC. The Windows app is new, so please [report any problem](https://github.com/rilwis/tshot/issues) you find.

1. Download [**TShot.exe**](https://github.com/rilwis/tshot/releases/latest/download/TShot.exe), move it to a folder you want to keep it in, and open it. There is nothing to install.
2. TShot is not code-signed, so Windows may show **Windows protected your PC**. Click **More info**, then **Run anyway**.
3. If TShot says that another app is using <kbd>Print Screen</kbd>, turn off that key in the other app, then open TShot again.

TShot is now in the notification area of the taskbar, ready to capture.

The Windows app updates itself in the same way. If it can't, for example because it is in a folder that TShot can't write to, **Download TShot…** appears in the menu of its icon. It doesn't open at login yet.

Version 1.2.0 for Windows can't update itself. Quit TShot, download the new version and replace the file.

## Use

1. Press <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> (Mac) or <kbd>Print Screen</kbd> (Windows) and drag over an area. The image is copied when you release the mouse.
2. Drag the edges or corners to resize the area. To move it, drag inside it with the Select tool.
3. Add your annotations.
4. Copy the result, save it, upload it, or press <kbd>Esc</kbd> to close without saving.

If you switch to another app while annotating, TShot copies the annotated image and closes.

### Shortcuts

On Windows, use <kbd>Ctrl</kbd> instead of <kbd>⌘</kbd>, and <kbd>Shift</kbd> is <kbd>⇧</kbd>.

| Key | Action |
|---|---|
| <kbd>V</kbd> | Select, move and resize annotations, or move the captured area |
| <kbd>A</kbd> | Arrow |
| <kbd>T</kbd> | Text (<kbd>Enter</kbd> to finish, <kbd>⇧</kbd><kbd>Enter</kbd> for a new line) |
| <kbd>R</kbd> | Rectangle |
| <kbd>B</kbd> | Pixelate |
| <kbd>N</kbd> | Number (1, 2, 3… renumbered when you delete one) |
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> | Size: small, medium, large |
| <kbd>Delete</kbd> | Delete the selected annotation |
| <kbd>⌘</kbd><kbd>Z</kbd> / <kbd>⌘</kbd><kbd>⇧</kbd><kbd>Z</kbd> | Undo / redo (also <kbd>Ctrl</kbd><kbd>Y</kbd> on Windows) |
| <kbd>⌘</kbd><kbd>C</kbd> | Copy the image with annotations and close |
| <kbd>⌘</kbd><kbd>S</kbd> | Save to a file and close |
| <kbd>⌘</kbd><kbd>U</kbd> | Upload, copy the link and close |
| <kbd>Esc</kbd> | Close |

Files are saved to your Pictures folder with names like `2026-12-23 at 20.45.10.webp`. To change the folder, use the menu bar icon on a Mac, or right-click the taskbar icon on Windows. The Mac menu also has **Open at Login**.

### Good to know

- Pixelation can sometimes be reversed. Don't rely on it for passwords or card numbers; leave them out of the capture.
- On a Mac, if TShot ever crashes, <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> stays off until you open it again. Quitting normally gives the shortcut back to macOS.
- On Windows 11, TShot turns off **Use the Print screen key to open screen capture** (**Settings → Accessibility → Keyboard**) while it is running and restores it when you quit. If TShot ever crashes, open it and quit it once to restore the setting.

## License

TShot is free software under the [GNU General Public License v3.0](LICENSE). It includes [libwebp](https://chromium.googlesource.com/webm/libwebp), which has a BSD license.
