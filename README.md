<h1><img src="docs/icon.png" width="40" align="top" alt=""> TShot</h1>

A tiny screenshot tool for macOS. Press <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd>, drag over an area, mark it up right there on the screen, and paste it anywhere.

![TShot annotating a selected area with numbers, an arrow, text, a rectangle and pixelation](docs/screenshot.png)

## Why TShot

- **Really light.** The whole app is about 420 KB. It sits in the menu bar at 0% CPU and uses around 10 MB of memory while idle. It is written in Swift and AppKit, with no Electron and no background services.
- **The shortcut you already know.** TShot takes over <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> while it is running and gives it back to macOS when you quit. <kbd>⌘</kbd><kbd>⇧</kbd><kbd>3</kbd> and <kbd>⌘</kbd><kbd>⇧</kbd><kbd>5</kbd> keep working as usual.
- **Annotate in place.** The screen freezes and the tools appear next to your selection. There is no separate editor window to open, move or close.
- **Copied before you ask.** The image is on the clipboard as soon as you release the mouse, ready to paste into Slack, a chat or a document.
- **Small files.** On save, TShot compresses the image as PNG, JPEG, lossy WebP and lossless WebP, then keeps the smallest one.
- **Sharp on Retina.** Captures keep every pixel of a Retina display, both on the clipboard and in saved files.

As an example of the file sizes, this is a 1440 × 960 test image with annotations:

| Format | Size |
|---|---|
| JPEG | 388 KB |
| PNG | 322 KB |
| WebP, lossy | 149 KB |
| **WebP, lossless (kept)** | **62 KB** |

## Install

You need macOS 15 or later on Apple Silicon. TShot is built from source, which takes a few steps:

1. Install the Xcode Command Line Tools:

   ```bash
   xcode-select --install
   ```

2. Install the WebP library with [Homebrew](https://brew.sh). It is only needed to build; the app has it built in.

   ```bash
   brew install webp
   ```

3. Get the code, then build and install the app to `/Applications`:

   ```bash
   git clone https://github.com/rilwis/tshot.git
   cd tshot
   ./build.sh install
   ```

4. Allow TShot in **System Settings → Privacy & Security → Screen & System Audio Recording**, then quit TShot from the menu bar and open it again.

The build script signs the app with a certificate it creates in `.signing/`, so macOS remembers the permission when you rebuild. Keep that folder private.

To update, run `git pull` and `./build.sh install` again.

## Use

1. Press <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> and drag over an area. The image is copied when you release the mouse.
2. Drag the edges or corners if you want to adjust the area.
3. Add your annotations.
4. Press <kbd>⌘</kbd><kbd>C</kbd> to copy the result, <kbd>⌘</kbd><kbd>S</kbd> to save it, or <kbd>Esc</kbd> to close without saving.

If you switch to another app while annotating, TShot copies the annotated image and closes.

### Shortcuts

| Key | Action |
|---|---|
| <kbd>V</kbd> | Select, move and resize annotations |
| <kbd>A</kbd> | Arrow |
| <kbd>T</kbd> | Text (<kbd>Enter</kbd> to finish, <kbd>⇧</kbd><kbd>Enter</kbd> for a new line) |
| <kbd>R</kbd> | Rectangle |
| <kbd>B</kbd> | Pixelate |
| <kbd>N</kbd> | Number (1, 2, 3… renumbered when you delete one) |
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> | Size: small, medium, large |
| <kbd>Delete</kbd> | Delete the selected annotation |
| <kbd>⌘</kbd><kbd>Z</kbd> / <kbd>⌘</kbd><kbd>⇧</kbd><kbd>Z</kbd> | Undo / redo |
| <kbd>⌘</kbd><kbd>C</kbd> | Copy the image with annotations and close |
| <kbd>⌘</kbd><kbd>S</kbd> | Save to a file and close |
| <kbd>Esc</kbd> | Close |

Files are saved to `~/Pictures` with names like `2026-12-23 at 20.45.10.webp`. You can change the folder, or turn on **Open at Login**, from the menu bar icon.

### Good to know

- Pixelation can sometimes be reversed. Don't rely on it for passwords or card numbers; leave them out of the capture.
- If TShot ever crashes, <kbd>⌘</kbd><kbd>⇧</kbd><kbd>4</kbd> stays off until you open it again. Quitting normally gives the shortcut back to macOS.

## Development

```bash
./build.sh          # build to build/TShot.app
./build.sh install  # build, install to /Applications and open
./build.sh test     # run the UI tests; no screen recording permission needed
```
