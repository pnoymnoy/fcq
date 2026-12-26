FCQ and what it is built from, with their licenses

FCQ: the MIT License (LICENSE.txt), with parts of the F-Chat 3.0 client (F-List) and of F-Chat
Rising (its contributors) under the same license.

Qt (https://www.qt.io), by The Qt Company Ltd and other contributors: the GNU Lesser General Public
License 3.0 (LGPL-3.0.txt, which adds to GPL-3.0.txt). FCQ uses Qt's libraries as Qt ships them, so
other builds of the same Qt version can replace them. Qt's source, every version kept:
https://download.qt.io/archive/qt/. The folder qt/ is Qt's own list (SPDX) of its parts, the work of others it carries
among them (FFmpeg, ICU, HarfBuzz, PCRE2…), each with its copyright and license.

The Rust crates built into the program: rust-crates.txt.

Also under the MIT License (its text: LICENSE.txt): Bootstrap 4.6.2, Copyright (c) 2011-2022 The
Bootstrap Authors and Twitter, Inc. (in the F-Chat 3.0 log export's theme); Rust's standard library,
Copyright (c) The Rust Project contributors; and on Linux the ext-idle-notify-v1 protocol, Copyright
2015 Martin Gräßlin, 2022 Simon Ser.

Icons: some of the toolbar's are from Font Awesome Free 6.7.2 (Fonticons, Inc.,
https://fontawesome.com), under Creative Commons Attribution 4.0 (CC-BY-4.0.txt). On Linux, outside
KDE's style, the buttons' and menus' icons are KDE's Breeze icons (Copyright (C) 2014 Uri Herrera and
others, https://invent.kde.org/frameworks/breeze-icons), recolored, under the GNU Lesser General
Public License 3.0 or later (LGPL-3.0.txt).

Sounds: from KDE's Ocean sound theme (https://invent.kde.org/plasma/ocean-sound-theme), Copyright
2023, 2026 Guilherme Marçal Silva, unchanged, under Creative Commons Attribution-ShareAlike 4.0
(CC-BY-SA-4.0.txt).

gallery-dl (tools/), by Mike Fährmann and contributors (https://codeberg.org/mikf/gallery-dl),
for link previews: the GNU General Public License 2.0 (GPL-2.0.txt). It is a standalone build,
with Python and yt-dlp (https://github.com/yt-dlp/yt-dlp, the Unlicense) inside; gallery-dl.txt
names the build, whose page links its source.

The AppImage alone: system/ holds the copyright files of the Ubuntu packages whose libraries it
carries.
