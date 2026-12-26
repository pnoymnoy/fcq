<p align="center"><img src="app/icons/logo-256.png" alt="FCQ logo" width="200"></p>

> [!CAUTION]
> This client is still in testing. I've used it personally for some time, but there will likely be bugs that I would never find in my normal use. Being this early on, it's possible for the UI and other items to change significantly with updates.

FCQ (F-Chat Qt) is a desktop client for F-Chat. It's based around the best parts of F-Chat Rising's [(archive)](https://github.com/FatCatClient/fchat-rising) features and GUI, but, instead of an embedded browser, the interface is Qt Quick and the core is Rust, so FCQ stays lighter on memory and fits in with the rest of your desktop.

It currently runs on 64-bit Linux and Windows.

Screenshots and website soon™.

## Install

Get the latest version from [Releases](https://github.com/pnoymnoy/fcq/releases/latest):

| File | For |
|---|---|
| `fcq-…-linux-x86_64.AppImage` | Linux |
| `fcq-…-windows-x64-setup.exe` | Windows installer |
| `fcq-…-windows-x64-portable.zip` | Windows portable |

For portable on Linux, run it with `--appimage-portable-home` once.

### Requirements

- **Linux:** the AppImage needs glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40, or newer).
- **Windows:** Windows 10 1809 or newer, or Windows 11.
- A CPU from 2011 or newer.
- To remember passwords on Linux, a keyring.
- To check spelling on Linux, a Hunspell dictionary for your language.

## Features

- **From 3.0/Rising:** Ad management, BBCode bar, built-in profile viewer, eicon search, highlighted matches on profiles, configurable notifications.
- **Hidden users** still exist, but are global. Ads from specific genders can be hidden entirely (globally or per-character).
- **Live message previews:** Ever neglect to preview your BBCode before sending a message, only to make a fool of yourself? FCQ shows what your post will look like as you're typing it! Can be disabled.
- **Link previews** for images, videos, and audio, found with [gallery-dl](https://github.com/mikf/gallery-dl) instead of a browser. Can be disabled. gallery-dl can be configured to automatically update separately from FCQ, for when websites break current extraction methods.
- **Storing logs:** FCQ can use 3.0-style log directories for compatibility/easier syncing, or its own. FCQ's log format allows for faster searches, and much lower file sizes for large log history, particularly when storing ads (a real 70+ GB log directory compressed down to under 3 GB!).
- **Exporting logs:** 3.0's log export formats are both supported along with FCQ's own export format, which puts all days of a conversation in one HTML file that can be searched and sorted by date, size, and number of longer posts (as a barometer for days with more RP).
- **Status** with an optional reset timer, and an Idle status that uses activity on your computer, not activity in the program.
- **Settings** are global by default, so you don't have to configure new settings for every character. Per-character overrides still exist where it makes sense.
- **Snippets:** Have a collage you use frequently? You can store it (or any arbitrary text) for later!
- **Fits your desktop:** On Windows or Linux, it should better match how your system looks and feels. Or, use one of 3.0's original themes.

## Coming from another F-Chat client

If you have files stored from 3.0/Rising/Horizon/Frolic, you should be prompted to use their data. Channel settings/pinned chats/ads can transfer over, but are not shared. Logs can be shared, using 3.0's format, or FCQ's log format can be used instead. Don't run two clients on the same log folder at the same time.

## Privacy

FCQ has no telemetry. Besides F-List itself, it contacts:

- **xariah.net**, for the eicon picker.
- **GitHub**, for the daily update check (unless disabled), and for gallery-dl's updates (if enabled).
- **The sites of links you rest the cursor on**, for previews (unless disabled).

## Problems

Report them in [Issues](https://github.com/pnoymnoy/fcq/issues), with your system, FCQ's version, and the steps that lead there. You can also contact me on [F-List](https://www.f-list.net/c/fcq). FCQ isn't made or supported by F-List, so please don't ask its staff for help with it.

## Building

FCQ needs the Rust version in `rust-toolchain.toml`, a C++ compiler, and Qt 6.12 or newer with Qt Multimedia and Qt Image Formats, its `qmake` on `PATH`. On Linux it also needs these (Ubuntu's names):

```sh
sudo apt install lld pkg-config libdbus-1-dev libwayland-dev wayland-protocols libhunspell-dev \
    libxss-dev libx11-dev libgl1-mesa-dev libxkbcommon-dev
```

Then:

```sh
cargo build --release -p fcq   # target/release/fcq
cargo test --workspace         # the core's tests
tests/smoke.sh                 # the whole program against a (local) mock server
```

`packaging/linux.sh` and `packaging/windows.ps1` make the release files, and list what else they need.

The code is in two parts: `core` (Rust: the protocol, logs, BBCode, previews) and `app` (the Qt Quick interface and its Rust and C++ glue).

## Credits

FCQ builds on the [F-Chat 3.0 client](https://github.com/f-list/chat3client) by F-List (its behavior and its themes) and on F-Chat Rising [(archive)](https://github.com/FatCatClient/fchat-rising). Previews use [gallery-dl](https://github.com/mikf/gallery-dl). The sounds are from KDE's [Ocean](https://invent.kde.org/plasma/ocean-sound-theme) by Guilherme Marçal Silva ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)). Some icons are from [Font Awesome Free](https://fontawesome.com) ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), and on Linux outside KDE the buttons' and menus' icons are KDE's [Breeze](https://invent.kde.org/frameworks/breeze-icons) ([LGPL 3.0 or later](https://www.gnu.org/licenses/lgpl-3.0.html)).

Built with [Qt](https://www.qt.io/) and [cxx-qt](https://github.com/KDAB/cxx-qt).

FCQ was made with assistance from large language models. Most of the automated testing is LLM-generated.

## License

[MIT](LICENSE).
