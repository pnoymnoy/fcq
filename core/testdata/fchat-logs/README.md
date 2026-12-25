# Logs in F-Chat 3.0's format

Real log files written by a client that logs as 3.0 does (Frolic 0.8.12, Linux x64 AppImage), in F-Chat's
folder layout: `<Character>/logs/<conversation>` plus `.idx`. Nothing here was edited or produced by FCQ.
Made 2026-12-17; the sessions' dates (2026-03-10, -11, -14) are faked, see below.

Two characters (`Tester`, `Alt Character`) of FCQ's mock server (core/examples/mock_chat.rs, nothing from
F-List, no real accounts): private conversations both ways, channel messages from several people, `/me`
actions, ads, rolls, the console (`_`, events), BBCode, Unicode and emoji, multi-line and long (3 to 5 kB)
posts, and three local days for the day index.

How: the client's URLs pointed at the mock, run in a throwaway profile with no network but loopback, driven over
the Chrome DevTools Protocol (login, `/join`, messages, `/me`, `/roll`), `TZ=UTC`, and `Date` in the chat page
shifted to start at noon UTC of the three dates (3.0 logs by receipt time). All times stay within 12:00-12:45
UTC so the local day is the same in every zone except at the extremes; the tests pin `TZ=UTC` anyway.
The settings folders were left out.

`SHA256SUMS` lists every file here (other than the README and itself): the test fails if one is added,
removed or changed. If the fixture is ever remade, regenerate it with
`cd core/testdata/fchat-logs && find . -type f ! -name SHA256SUMS ! -name README.md | sort | xargs -d '\n' sha256sum | sed 's#  \./#  #' > SHA256SUMS`.
