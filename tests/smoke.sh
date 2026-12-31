#!/bin/sh
# FCQ's app-level smoke tests: the real app (debug build, offscreen) against the mock server, built
# with the `dev` feature and driven by its test harness (`--dev-open ...`), checked by what it
# prints. `cargo test` covers the core.
# usage: tests/smoke.sh   (exit 0 = all passed, a failed run's output is kept)
set -u
cd "$(dirname "$0")/.."
cargo build -q -p fcq --features dev && cargo build -q -p fcq-core --example mock_chat || exit 1
build=${CARGO_TARGET_DIR:-target}
dir=$(mktemp -d /tmp/fcq-smoke.XXXXXX)
failed=0
# Windows (Git Bash): FCQ gets native paths. It keeps its files under APPDATA/LOCALAPPDATA there.
win=
# Qt's offscreen platform there reads fonts from a folder (none of its own). Logs go to stderr.
case "$(uname -s)" in MINGW* | MSYS*) win=1 dir=$(cygpath -m "$dir") && export QT_QPA_FONTDIR=C:/Windows/Fonts QT_FORCE_STDERR_LOGGING=1 ;; esac
# Windows checks for updates by default: nowhere real in tests.
[ -z "$win" ] || export FCQ_RELEASES=http://127.0.0.1:1/

# A check that can't run is skipped, unless its name is in FCQ_SMOKE_REQUIRE (CI): then it fails.
skip() {
    case " ${FCQ_SMOKE_REQUIRE:-} " in
        *" $1 "*) echo "FAILED  $2 (required here)"; failed=1 ;;
        *) echo "skipped $2" ;;
    esac
}

port_busy() {
    if [ -n "$win" ]; then netstat -an | grep -q ':8723 .*LISTENING'; else ss -ltn | grep -q ':8723 '; fi
}

qml_dir=$({ qmake6 -query QT_INSTALL_QML || qmake -query QT_INSTALL_QML; } 2>/dev/null)

run() {
    ms=$1
    shift
    rm -rf "$dir/config" "$dir/cache" "$dir/data" "$dir/downloads" "$dir/second.rc"
    mkdir -p "$dir/downloads"
    quiet='{"notifications": false, "play_sound": false}'
    mkdir -p "$dir/config/fcq"
    [ -z "${before:-}" ] || eval "$before"
    echo "${SETTINGS:-$quiet}" > "$dir/config/fcq/settings.json"
    while port_busy; do sleep 0.5; done
    if [ -n "${second:-}" ]; then
        (
            sleep 3
            XDG_CONFIG_HOME=$dir/config XDG_CACHE_HOME=$dir/cache XDG_DATA_HOME=$dir/data APPDATA=$dir/config LOCALAPPDATA=$dir/cache QT_QPA_PLATFORM=offscreen \
                timeout 20 "$build"/debug/fcq > "$dir/second.out" 2>&1
            echo "$?" > "$dir/second.rc"
        ) &
    fi
    FCQ_MOCK_ASSETS=tests/assets timeout 120 "$build"/debug/examples/mock_chat > "$dir/mock.log" 2>&1 &
    mock=$!
    sleep 0.5
    XDG_CONFIG_HOME=$dir/config XDG_CACHE_HOME=$dir/cache XDG_DATA_HOME=$dir/data XDG_DOWNLOAD_DIR=$dir/downloads QT_QPA_PLATFORM=offscreen \
    APPDATA=$dir/config LOCALAPPDATA=$dir/cache \
    FCQ_SITE=http://127.0.0.1:8722/ FCQ_HOST=ws://127.0.0.1:8723 FCQ_STATIC=http://127.0.0.1:8722/static/ \
    FCQ_EICONS=http://127.0.0.1:8722/eicons/ FCQ_PREVIEW_LOCAL=1 FCQ_DEV_LOGIN=${LOGIN:-tester:pw:Tester} \
        ${wrap:-} timeout 120 "$build"/debug/fcq "$@" --grab "$dir/grab.png" "$ms" > "$dir/out" 2>&1
    rc=$?
    # Every run quits by itself (--grab) with 0: a crash (128 + signal) or the timeout (124) is a failure.
    if [ $rc != 0 ]; then
        echo "FAILED  run $*: FCQ exited with status $rc ($dir/out)"
        failed=1
    fi
    if [ -n "$win" ]; then
        # No exec on Windows: a restart is a new FCQ, part of the run until it's done.
        for _ in $(seq 240); do tasklist //FI "IMAGENAME eq fcq.exe" //NH | grep -q fcq.exe || break; sleep 0.5; done
        # FCQ joins the run's folders (given with /) with \. Compared with / here.
        D=$dir perl -pi -e 's{\\+}{/}g if index($_, $ENV{D}) >= 0' "$dir/out"
    fi
    kill $mock 2>/dev/null
    wait $mock 2>/dev/null
}

# Dialogs over the chat for the runs that check those (a window of its own is the default). Runs
# that scroll need more to show than the view holds whatever the system font (a bare container's 9
# pt fit the whole conversation): text size set.
bigtext='"custom_font_size": true, "font_size": 14'
over='{"notifications": false, "play_sound": false, "separate_windows": false}'

# A record of 3.0's logs: little-endian time, type (a message), sender, text and size. Plain sh
# (dash's printf knows octal escapes, not \x).
le() {
    v=$1 out=
    for _ in $(seq "$2"); do out="$out$(printf '\\%03o' $((v & 255)))"; v=$((v >> 8)); done
    printf "$out"
}
record() { le "$1" 4; printf '\000'; le ${#2} 1; printf '%s' "$2"; le ${#3} 2; printf '%s' "$3"; le $((8 + ${#2} + ${#3})) 2; }
seed_bob() {
    d=$dir/config/fchat/data/Alt/logs
    mkdir -p "$d"
    printf '\003Bob' > "$d/bob.idx"
    { le $((1779278400 / 86400)) 2; le 0 5; } >> "$d/bob.idx"
    { record 1779278400 Alt "hello Bob"; record 1779278460 Bob "the lighthouse keeper waved"; record 1779278520 Alt "bye"; } > "$d/bob"
    d=$dir/config/fchat/data/Tester/logs
    mkdir -p "$d"
    : > "$d/bob"
    printf '\003Bob' > "$d/bob.idx"
    long=$(printf 'A long post. %.0s' $(seq 30))
    for day in 0 1 2 3 4; do
        t=$((1779451200 + day * 86400))
        { le $((t / 86400)) 2; le "$(wc -c < "$d/bob")" 5; } >> "$d/bob.idx"
        for i in $(seq 0 29); do
            text="line $i of day $((day + 1))"
            [ $((day % 2)) = 1 ] && [ $((i % 3)) = 0 ] && text=$long
            [ $((day % 2)) = 0 ] && [ "$i" = $((day == 2 ? 15 : 7)) ] && text="$text by the lighthouse"
            sender=Tester
            [ $((i % 2)) = 1 ] && sender=Bob
            record $((t + i * 60)) "$sender" "$text" >> "$d/bob"
        done
    done
}

# verdict <check> <1 if it holds> <what was wrong>. A run that ended before its screenshot fails
# too: what it printed until then proves little.
verdict() {
    if [ "$2" != 1 ]; then
        echo "FAILED  $1: $3 in $dir/out"
        failed=1
    elif [ -z "${quits:-}" ] && ! grep -qF "DEVGRAB done" "$dir/out"; then
        echo "FAILED  $1: the run ended before its screenshot ($dir/out)"
        failed=1
    else
        echo "ok      $1"
    fi
}

expect() { if grep -qF "$2" "$dir/out"; then verdict "$1" 1; else verdict "$1" 0 "no \"$2\""; fi; }
expect_re() { if grep -qE "$2" "$dir/out"; then verdict "$1" 1; else verdict "$1" 0 "no /$2/"; fi; }
refute() { if grep -qF "$2" "$dir/out"; then verdict "$1" 0 "\"$2\""; else verdict "$1" 1; fi; }
expect_quit() { quits=1; expect "$@"; quits=; }

# QML lint on the QML files as the app has them (beside the generated qmldir and type info). Any
# warning fails. "unqualified" and "missing-property" are off (hundreds: every delegate's outer ids,
# untyped Loader items).
lint() {
    qmllint=${QMLLINT:-}
    for q in qmllint6 qmllint /usr/lib64/qt6/bin/qmllint /usr/lib/qt6/bin/qmllint; do
        [ -n "$qmllint" ] || qmllint=$(command -v $q)
    done
    if [ -z "$qmllint" ]; then skip qmllint "qmllint (not found; set QMLLINT)"; return; fi
    # The dev build's module (it lists the Dev*.qml files too). The newest, as older builds' folders stay.
    gen=$(dirname "$(ls -t $(grep -l DevPage "$build"/debug/build/fcq-*/out/qt-build-utils/qml_modules/fcq/qmldir "$build"/debug/build/fcq/*/out/qt-build-utils/qml_modules/fcq/qmldir 2>/dev/null) | head -1)")
    mkdir -p "$dir/lint/fcq/native"
    # The generated qmldir names files as qml/<name>. EiconImage, InputFormat, Spell, Tray and
    # IdleWatch are registered by eicon.cpp, inputformat.cpp, spell.cpp, tray.cpp and idle.cpp.
    (sed 's| qml/| |' "$gen/qmldir"; echo "depends QtQml.Models") > "$dir/lint/fcq/qmldir"
    cp "$gen/plugin.qmltypes" app/qml/*.qml "$dir/lint/fcq/"
    printf 'module fcq.native\nEiconImage 1.0 EiconImage.qml\nInputFormat 1.0 InputFormat.qml\nSpell 1.0 Spell.qml\nTray 1.0 Tray.qml\nIdleWatch 1.0 IdleWatch.qml\n' > "$dir/lint/fcq/native/qmldir"
    printf 'import QtQuick\nItem { property url source; property size frameSize }\n' > "$dir/lint/fcq/native/EiconImage.qml"
    printf 'import QtQml\nQtObject { property var document; property var analysis; property var openTags; property var colors; property int cursorPosition; property int selectionStart; property int selectionEnd; property var images; property int imageSide; property bool preview; property bool fixes; property bool spellcheck; property string spellLanguage; property var tags; signal cursorChanged; signal laidOut; function linkAt(at) {} function dimmedFrom() {} function refresh() {} function misspelling(at) {} function replace(a, b, c) {} }\n' > "$dir/lint/fcq/native/InputFormat.qml"
    printf 'import QtQml\nQtObject { function languages() {} function defaultLanguage() {} function suggestions(w) {} function add(w) {} function ignore(w) {} }\n' > "$dir/lint/fcq/native/Spell.qml"
    printf 'import QtQml\nQtObject { property string tooltip; property bool available; signal activated; signal messageClicked; signal showRequested; signal quitRequested; function showMessage(a, b, c) {} }\n' > "$dir/lint/fcq/native/Tray.qml"
    printf 'import QtQml\nQtObject { property int minutes; property bool idle }\n' > "$dir/lint/fcq/native/IdleWatch.qml"
    if "$qmllint" -I "$dir/lint" -W 0 --unqualified disable --missing-property disable \
        --unused-imports warning "$dir/lint/fcq/"*.qml > "$dir/lint.out" 2>&1; then
        echo "ok      qmllint finds no QML mistakes"
    else
        echo "FAILED  qmllint: see $dir/lint.out"
        failed=1
    fi
}
lint

combo() {
    runner=${QMLTESTRUNNER:-}
    for q in qmltestrunner6 qmltestrunner /usr/lib64/qt6/bin/qmltestrunner /usr/lib/qt6/bin/qmltestrunner; do
        [ -n "$runner" ] || runner=$(command -v $q)
    done
    if [ -z "$runner" ]; then skip qmltestrunner "combo box test (qmltestrunner not found)"; return; fi
    mkdir -p "$dir/combo"
    cp app/qml/KeyComboBox.qml tests/qml/tst_keycombobox.qml "$dir/combo/"
    for style in org.kde.desktop Basic; do
        if [ $style != Basic ] && [ ! -d "$qml_dir/$(echo $style | tr . /)" ]; then echo "skipped dropdowns follow typing ($style): not installed"; continue; fi
        if QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=$style timeout 60 "$runner" -input "$dir/combo/tst_keycombobox.qml" > "$dir/combo.out" 2>&1; then
            echo "ok      dropdowns follow typing ($style)"
        else
            echo "FAILED  dropdowns follow typing ($style): see $dir/combo.out"
            failed=1
        fi
    done
}
combo

run 8000 --dev-at 1000 --dev-open settings:@Notifications
expect "settings window lists a page's settings" "DEVSETTINGS Notifications 8"
refute "settings window has no QML errors" "SettingsDialog.qml"
SETTINGS='{"notifications": false, "play_sound": false, "show_avatars": false}' run 8000 --dev-at 1000 --dev-open "settings:Appearance|settings:Notifications"
expect "settings that need another are grayed out while it's off" "grayed:font_size,show_avatar_in_message,show_avatar_near_input"
expect "(notifications and sounds too)" "grayed:sound_volume,always_notify,notify_friend_sign_in"
run 8000 --dev-at 1000 --dev-open settings:@Hidden
expect "the gender checklist is on the Hidden page" "DEVSETTINGS Hidden 1"
refute "and loads without QML errors" "GenderList.qml"
run 8000 --dev-at 1000 --dev-open dialog:message
expect "the message prompt's OK waits for a valid name" "DEVMESSAGEOK false"
run 8000 --dev-at 1000 --dev-open dialog:reportnone
expect "a report without a conversation says no log is attached" "DEVREPORT none false"
run 9000 --dev-at 1000 --dev-open "chan:frontpage|dialog:reportchannel"
grep '^report: ' "$dir/mock.log" >> "$dir/out"
expect "a channel's Report button alerts the moderators about no one in particular" "DEVREPORT true Alert the moderators | Reporting: no one in particular in frontpage"
expect_re "a report after /clear still has the log" 'report: [0-9]{3,} log bytes from Some\("Tester"\) about None'
run 8000 --dev-at 1000 --dev-open settings:Previews
expect "the Previews page lists its settings" "DEVSETTINGS Previews 3"
refute "and they load without QML errors" "SettingsDialog.qml"
run 8000 --dev-at 1000 --dev-open settings:Advanced
expect "the Advanced page lists proxy and cache" "DEVSETTINGS Advanced 3"
refute "and they load without QML errors" "SettingsDialog.qml"

SETTINGS=$over run 12000 --dev-at 1500 --dev-open "eicons|clockcheck|clockcheck|eicontile|swatchopen|swatchkey"
expect "Tab reaches the eicon grid in one stop" "DEVKEYS eicon grid true true"
expect "Right then Enter picks the next eicon tile" "DEVKEYS eicon picked true"
expect "a colour swatch takes focus" "DEVKEYS swatch true"
expect "Space on a focused swatch inserts its colour" "DEVKEYS swatch text [color=red]"

SETTINGS=$over run 9000 --dev-at 1500 --dev-open "eicons|eiconpick:Heart|eiconpick:Star|eiconpick:HEART"
expect "the eicon picker opens as a dialog" "DEVEICONS true over true"
expect "inserted eicons are Recent, latest first, once" "DEVEICONS recent heart,star"
if cat /dev/null $(grep -rl recent_eicons "$dir/data" "$dir/config" 2>/dev/null) 2>/dev/null | tr -d ' \n' | grep -q '"recent_eicons":\["heart","star"\]'; then echo "ok      recent eicons are saved"; else echo "FAILED  recent eicons are saved"; failed=1; fi

# The pointer stays at the view's right end, off the messages' links (whose previews would go out to
# the network). Offscreen has no KDE scheme, so System uses FCQ's own colors, checked too.
run 9000 --dev-at 1000 --dev-open "look:light,dark,system"
refute "state colors darken on a light theme" "DEVCOLORS light #27ae60"
expect_re "(which was shown)" 'DEVCOLORS light #[0-9a-f]+'
expect "and stay Breeze's where they read" "DEVCOLORS dark #27ae60 #f67400 #da4453 #c9a227"

SETTINGS="{\"notifications\": false, \"play_sound\": false, $bigtext}" run 12000 --dev-at 1000 --dev-open "chan:frontpage|none|none|none|none|none|none|wheelcheck" --dev-mouse "wait;wait;wait;wait;wait;wait;wait;wait;wait;wait;wait;wait;0,810,300;0,812,302;5,812,302;5,812,302;5,812,302;wait;wait"
expect "the wheel scrolls up and stays" "DEVWHEEL false false"

run 20000 --dev-at 1000 --dev-open follow
expect "the chat follows new messages" "DEVFOLLOW true true"
expect "a selection copies across messages" "DEVSELECT lines 3"
FCQ_MOCK_LOAD=1 run 20000 --dev-at 1000 --dev-open follow
expect "a selection copies from messages out of view" "DEVSELECT all true true"
refute "whose lines take every role of the row" "Setting initial properties failed"
refute "and go without errors" "BBText.qml"
expect "an expanded ad stays expanded after its row was gone" "DEVAD true true false"

run 8000 --dev-at 1500 --dev-open logoutbutton
expect "the menu's Log Out asks first" "DEVLOGOUT asked Tester is still connected to chat. Would you like to disconnect?"
expect "and keeps the tab at character select" "DEVLOGOUT tabs 1 phase characters"

run 8000 --dev-at 1500 --dev-open "account|logoutbutton|loginsettings"
expect "the header opens this character's menu" "DEVACCOUNT true View Profile,Set Status...,Ads...,Search Characters...,Settings...,Log Out"
expect "character select has Settings…" "DEVLOGINSETTINGS true"

run 6000 --dev-at 1000 --dev-open rememberpassword
expect "Remember password starts ticked" "DEVREMEMBER true"
SETTINGS=$(cat "$dir/config/fcq/settings.json") run 6000 --dev-at 1000 --dev-open rememberpassword
expect "and stays unticked once unticked" "DEVREMEMBER false"

run 6000 --dev-at 1000 --dev-open newtab
expect "the + tab adds a tab and shows it" "DEVNEWTAB 2 1"

long="Wwwwwwwwwwwwwwwwwww"
LOGIN="tester:pw:${long}a,${long}b,${long}c,${long}d" SETTINGS='{"notifications": false, "play_sound": false, "dialog_sizes": {"main": [800, 560]}}' run 7000 --dev-tabs 4 --dev-at 1000 --dev-open newtab
expect "long names leave the + tab in the window, and the fifth tab is the last" "DEVNEWTAB 5 4 fitted true still there false"
refute "however often it's asked for" "DEVNEWTAB 6"
refute "and sizing the tabs isn't a loop" "Binding loop"

FCQ_MOCK_DROP=1 run 8000 --dev-at 1000 --dev-open "charnow|none|none|chan:elsewhere|charnow|converror"
expect "a new login is connected" "DEVCHARNOW Tester connected"
expect "a dropped connection shows as reconnecting at once" "DEVCHARNOW Tester reconnecting"
expect "a channel link clicked meanwhile says why nothing happens" "DEVCONVERROR reconnecting You are not connected."

run 16000 --dev-at 1500 --dev-open "disconnect|charlist|key:65:0|charlist|key:16777220:0|charnow|disconnect|charlist|chartaken:Tester|charlist"
expect "character select lists the account's characters, the last one used first and chosen" "DEVCHARS Tester,Alt Character at 0 focus true"
expect "typing jumps to a name" "DEVCHARS Tester,Alt Character at 1"
expect "Enter connects the chosen one" "DEVCHARNOW Alt Character connected"
expect "which then comes first" "DEVCHARS Alt Character,Tester at 0"
expect "a character on another tab isn't listed" "DEVCHARS Alt Character at 0"
run 12000 --dev-at 1500 --dev-open "disconnect|key:65:0|touchsettings|charlist"
expect "an unrelated settings change keeps the chosen character" "DEVCHARS Tester,Alt Character at 1"

LOGIN="tester:pw:Tester,Alt Character" run 9000 --dev-tabs 2 --dev-closetab 0
expect "closing a tab shows the next one" "DEVCLOSETAB current 0 phase connected"
refute "and the closed tab's view leaves no errors" "invalid context"

SETTINGS='{"notifications": false, "play_sound": false, "close_action": "quit"}' run 7000 --dev-close close
expect "a remembered Quit asks before logging out" 'DEVCLOSE close asked true "Quit FCQ?" prompt false visible true'
SETTINGS='{"notifications": false, "play_sound": false, "close_action": "tray"}' run 7000 --dev-close tray
expect "the tray's Quit asks, in the window brought back" 'DEVCLOSE tray asked true "Quit FCQ?" prompt false visible true'
SETTINGS='{"notifications": false, "play_sound": false, "close_action": "tray"}' run 7000 --dev-close close
# Qt's offscreen platform has a tray only when a platform theme plugin (KDE's, qt6ct) brings one
# over D-Bus: not on Windows, nor in a bare container. Without one the close asks, the other half of
# this.
if [ -n "$win" ]; then :
elif grep -qF ' tray true' "$dir/out"; then expect "closing into the tray asks nothing" 'DEVCLOSE close asked false "" prompt false visible false'
else expect "with no tray, closing into it asks what to do" 'DEVCLOSE close asked false "" prompt true visible true'; fi
run 7000 --dev-close pick
SETTINGS=
expect_quit "closing asks what to do" 'DEVCLOSE pick asked false "" prompt true'
expect_quit "the close prompt's Quit doesn't ask again" "DEVCLOSE picked quit, asked false"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|type:x [eicon]shortx[/eicon]|spots"
expect "an eicon that isn't square shows square" "apart - frames 50x50"
other=$(grep '^agent ' "$dir/mock.log" | grep -v '^agent "FCQ/[0-9]' | head -1)
grep -q '^agent .* /static/' "$dir/mock.log" && [ -z "$other" ] && verdict "site and image requests name FCQ" 1 || verdict "site and image requests name FCQ" 0 "$other"
run 10000 --dev-at 1000 --dev-open "chan:frontpage|type:x [eicon]flakyx[/eicon]|spots|type:y|type:x [eicon]flakyx[/eicon]|spots"
expect "an eicon whose load failed draws nothing" "apart - frames -1x-1"
expect "a failed eicon isn't kept: the next one loads it again" "apart - frames 50x50"
run 9000 --dev-at 1000 --dev-open "chan:frontpage|type:x [eicon]svgx[/eicon]|spots"
expect "an eicon in a format F-List doesn't serve isn't decoded" "apart - frames -1x-1"

SETTINGS="{\"notifications\": false, \"play_sound\": false, \"event_messages\": true, $bigtext}" run 9000 --dev-at 1500 --dev-open "chan:frontpage|homeend"
expect "Home leaves the newest message" "DEVHOMEEND home false false"
expect "End scrolls to it and follows" "DEVHOMEEND end true true"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|postingicon|campaign:frontpage|postingicon"
expect "no ad icon in the header before posting" "DEVPOSTINGICON false"
expect "and one while posting" "DEVPOSTINGICON true"

run 9000 --dev-at 2500 --dev-open "chan:frontpage|ranks|campaign:frontpage"
expect "a campaign marks its channel" "#frontpage campaign"
expect "a campaign counts on the Ads button" " ads 1"
expect "messages carry their senders' rank icons" "DEVRANKS Grumpy Cat:gem,Herm Hero:key,Taur Tom:star"

run 16000 --dev-at 800 --dev-open "chan:frontpage|campaign:frontpage|ads:button|ads:state|ads:renew|ads:state|ads:stop|ads:state|campaign:frontpage|ads:stopall|ads:state|campaign:frontpage|dialog:close|ads:strip|ads:state"
expect "Ads opens Post Ads, a campaign shows as a Posting now row, and its channel reads (posting)" "DEVADS open true rows frontpage:60 boxes #frontpage (posting)"
expect "Renew moves a row's stop later" "DEVADS open true rows frontpage:180"
verdict "Stop removes its row, and Stop All every row" "$([ "$(grep -cF 'DEVADS open true rows  boxes #frontpage stripbuttons 0' "$dir/out")" = 2 ] && echo 1 || echo 0)"
expect_re "and Post Ads opens from it" "DEVADS open true rows frontpage:[0-9]+ .*stripbuttons 0"

SETTINGS='{"notifications": false, "play_sound": false, "clock": "12"}' run 9000 --dev-at 1500 --dev-open "clockcheck|clock:24"
SETTINGS=
expect "the 12-hour clock" "DEVCLOCK 3:05 PM"
expect "the 24-hour clock, set live" "DEVCLOCK 15:05"

run 8000 --dev-at 2500 --dev-open "rows|rows"
expect "a PM they wrote last awaits a reply" " awaiting"
expect "unread private messages mark the tab" "unread true"

run 14000 --dev-at 1000 --dev-open switch
expect "a channel comes back with its draft" 'DEVSWITCH #frontpage "front draft" true true'
expect "the console comes back with its draft" 'DEVSWITCH _ "console draft" true true'
expect "a private conversation comes back with its draft" 'DEVSWITCH @bestie "pm draft" true true'

run 4000 --dev-at 500 --dev-open "typequit:late draft"
cp -r "$dir/config" "$dir/kept-config"
before='rm -rf "$dir/config"; cp -r "$dir/kept-config" "$dir/config"' run 4000 --dev-at 1000 --dev-open draftcheck
before=
expect "a draft typed just before quitting is there after a restart" 'DEVSWITCH _ "late draft"'
for leave in quit disconnect; do
    run 6000 --dev-at 700 --dev-open "posts:4|$leave"
    grep -rho 'post 3.npost 4' "$dir/config" >> "$dir/out"
    expect_quit "messages still waiting are a draft after $leave" 'post 3\npost 4'
done

run 14000 --dev-at 2000 --dev-open "chan:frontpage|relog:Alt Character|relogcheck"
expect "the first character had a channel open" "DEVRELOG Tester 1"
expect "the next character has none of its channels" "DEVRELOG Alt Character 0"

run 8000 --dev-at 1000 --dev-open "console|consolecheck"
expect "the console shows the toolbar, a limit counter and its slash commands" "DEVCONSOLE console true true 0 / 4096 9"
expect "a click on a command in Help puts it at the start of the box" "DEVHELP \"/"

if [ -z "$win" ]; then
SETTINGS='{"notifications": true, "always_notify": true, "play_sound": false}' wrap="env FCQ_TEST_NOTIFY_BUS=1 dbus-run-session --config-file=tests/bus.conf -- /usr/bin/python3 tests/notify-server.py" run 12000
SETTINGS=
expect "a notification's title isn't escaped" "DEVNOTIFY Kit O'Neil avatar"
expect "entities other clients left in a message show as characters" "body Hi & <hello>, it's me"
expect "the desktop's service gets markup escaped" "summary=Kit O'Neil body=Hi &amp; &lt;hello&gt;, it's me"
expect "a notification's avatar is fetched when not cached" "DEVNOTIFY Bestie avatar 100 x 100"
expect "notifications are normal urgency, the desktop's timeout, a click action" "NOTIFYCALL app=FCQ urgency=1 timeout=-1 actions=default desktop=io.github.pnoymnoy.fcq"
expect "a notification carries the sender's avatar" "image=100x100 summary=Bestie"
expect "a click on a notification comes back, with its activation token" "DEVNOTIFYCLICK test-token"
echo "NOTES $(grep -c "^NOTIFYCALL.*sent you a note: RE: Story" "$dir/out")" >> "$dir/out"
expect "two notes with one subject notify twice, a repeated one doesn't" "NOTES 2"
fi

run 26000 --select @bestie --dev-open input
expect "a tag away from the cursor takes no room, an empty pair shows" "DEVINPUT tag 0 true true"
expect "a link pasted into [sup] across lines is closed around" 'DEVINPUT link "[sup]a\nb[/sup][url=http://127.0.0.1:8722/z][/url][sup] c[/sup]" 43'
expect "one undo takes the fix back" 'DEVINPUT undo "[sup]a\nb[url=http://127.0.0.1:8722/z][/url] c[/sup]"'
expect "a link pasted into [url=] isn't wrapped again" 'DEVINPUT into url "[url=http://127.0.0.1:8722/z][/url]" 28'
expect "an eicon pasted into [sub] is closed around, typing goes on in [sub]" 'DEVINPUT eicon "[sub]a[/sub][eicon]x[/eicon][sub] b[/sub]" 33'
expect "Tab steps past an opening tag too (back into the [sub])" 'DEVINPUT tab into "[sub]a[/sub][eicon]x[/eicon][sub] b[/sub]" 33'
expect "Tab steps past one closing tag" 'DEVINPUT tab "[b][eicon]zzq[/eicon][/b]" 21'
expect "Tab again steps past the next" 'DEVINPUT tab again "[b][eicon]zzq[/eicon][/b]" 25'
expect "Shift+Tab steps back past one tag" 'DEVINPUT backtab "[b][eicon]zzq[/eicon][/b]" 21'
expect "Shift+Tab again steps back past the next" 'DEVINPUT backtab again "[b][eicon]zzq[/eicon][/b]" 13'
expect "Backspace in an empty tag pair takes the pair" 'DEVINPUT unpair "x " 2'
expect "and only an empty one" 'DEVINPUT backspace in "[b][/b]" 3'
expect "Backspace takes a whole emoji with its skin tone" 'DEVINPUT emoji 9 9'
expect "and a whole family joined by zero-width joiners" 'DEVINPUT emoji again 1 1'
expect "Tab inserts the innermost missing closing tag" 'DEVINPUT tab closes "[b][i]x[/i]" 11'
expect "Tab again inserts the next one" 'DEVINPUT tab closes again "[b][i]x[/i][/b]" 15'
expect "one undo takes an inserted closing tag back" 'DEVINPUT tab closes undo "[b][i]x" 7'
expect "the missing closing tag shows faint after the cursor" 'DEVINPUT offered "[/b]"'
expect "a partly typed closing tag shows its rest" 'DEVINPUT offered partly "b]"'
expect "Tab completes it" 'DEVINPUT tab completes "[b]x[/b]" 8'
expect "nothing is offered while another tag is typed" 'DEVINPUT offered other ""'
expect "a color name isn't completed while more than one color starts so" 'DEVINPUT color p "[color=p][/color]" 8'
expect "a color name isn't completed on a first unique match" 'DEVINPUT color pu "[color=pu][/color]" 9'
expect "a color name isn't completed before it's whole" 'DEVINPUT color purpl "[color=purpl][/color]" 12'
expect "a whole color name takes the cursor past the tag's end" 'DEVINPUT color purple "[color=purple][/color]" 14'
expect "one undo takes the typing back (a closed tag takes no text)" 'DEVINPUT color undo "[color=][/color]"'
expect "one undo takes typing back after the cursor went into a [sup]" 'DEVINPUT script undo "[sup]a[/sup] b"'
expect "one redo brings it back" 'DEVINPUT script redo "[sup]a[/sup] bc"'

expect "only the next closing tag shows, dimmed" "DEVINPUT dim 7 locked true after 0"
expect "closing tags followed by text aren't dimmed" "DEVINPUT dim text after -1"
expect "Enter sends by default" 'DEVINPUT send enter ""'
expect "Ctrl+Enter doesn't send by default" 'DEVINPUT send ctrl "hi"'

run 12000 --select @bestie --dev-open spell
if grep -qF "DEVSPELL unsupported" "$dir/out"; then
    skip spell "spell checking (no dictionaries)"
else
    expect "misspellings are marked, not tag words, names in tags or addresses" 'DEVSPELL ["teh","wrld"]'
    expect "slash commands aren't checked" 'DEVSPELL command []'
    expect "but /me is" 'DEVSPELL me ["teh","wrld"]'
    expect "a misspelling gets suggestions" "DEVSPELL fixes true"
    expect "a suggestion replaces the word" 'DEVSPELL replaced "/me the wrld"'
    expect "an ignored word isn't marked" 'DEVSPELL ignored []'
fi

run 9000 --dev-at 2000 --dev-open "chan:frontpage|post:waiting line|last"
expect "a post shows at once, waiting for the server" 'DEVLAST "waiting line" true'
expect "the same line shows as posted once the server answers" 'DEVLAST "waiting line" false'

SETTINGS='{"notifications": false, "play_sound": false, "send_key": "ctrl", "input_grows": false}' \
    run 26000 --select @bestie --dev-open input
expect "the grab bar shows with auto resize off" "DEVINPUT dim 7 locked false"
expect "Enter makes a new line when Ctrl+Enter sends" 'DEVINPUT send enter "hi\n"'
expect "Ctrl+Enter sends" 'DEVINPUT send ctrl ""'
run 8000 --dev-at 1000 --dev-open "chan:frontpage|type:x [eicon]heart[/eicon][eicon]star[/eicon][eicon]dance[/eicon]|spots"
expect "eicons in the input sit side by side" "apart 50,50 frames"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|type:[sub]abc[/sub] x^|type:[color=red][sub][s]abc[/s][/sub][/color] x^|type:[sup][s]a[/s][/sup] [sub]b[/sub] x^"
refute "no QFont pixel size warning from [sub], [sup], [s] and [color]" "QFont::setPixelSize"

SETTINGS=$over run 9000 --dev-at 1000 --dev-open "status:hi|key:66:67108864|focustext"
expect "Ctrl+B in the status message" 'DEVFOCUS "[b][/b]hi"'
SETTINGS=$over run 9000 --dev-at 1500 --dev-open "snippetedit|key:66:67108864|focustext"
expect "Ctrl+B in the snippet editor" 'DEVFOCUS "[b][/b][b]x[/b]"'

run 9000 --dev-at 1000 --dev-open "chan:frontpage|pin"
expect "middle-click pins a link's preview" "DEVPIN true true"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|pinmedia:huge.mp4"
expect "a video with huge pictures isn't decoded" "Qt Multimedia: Invalid data"
run 9000 --dev-at 1000 --dev-open "chan:frontpage|pinmedia:stream.mp3"
expect "a stream description disguised as music isn't followed" "Qt Multimedia: Could not open file"
run 26000 --dev-at 1000 --dev-open "chan:frontpage|pinmedia:damaged.png"
expect "a damaged picture's preview gives up" "tried: no data within 20 s | Qt Multimedia"
run 11000 --dev-at 1000 --dev-open "chan:frontpage|pinmedia:loop.mp4"
echo "loop.mp4 fetched $(grep -c 'media GET /media/loop.mp4' "$dir/mock.log") times" >> "$dir/out"
expect_re "a looping video isn't downloaded again" "loop.mp4 fetched [1-3] times"
run 22000 --dev-at 1000 --dev-open "chan:frontpage|pinmedia:page/loop.mp4|none|none|none|none|readypreview|pinmedia:page/loop.mp4?2|none|none|none|none|pinmedia:page/loop.mp4|none|none|none|none|none|readypreview"
echo "$(grep -c 'DEVREADY true' "$dir/out") previews, referers $(sed -n 's/^media GET .*referer="\([^ ]*\) .*/\1/p' "$dir/mock.log" | sort -u | xargs)" >> "$dir/out"
expect "a page named like a file previews that file, also after its address expired" "2 previews, referers http://127.0.0.1:8722/"
run 11000 --dev-at 1000 --dev-open "chan:frontpage|hoverlink|none|shownpreview|key:16777237:134217728|shownpreview"
expect "resting on a link shows its preview" "DEVSHOWN true"
expect "which goes with a switch by keyboard" "DEVSHOWN false"
run 9000 --dev-at 1000 --dev-open "chan:frontpage|menupin"
expect "the menu pins a preview the pointer left" "DEVMENUPIN true true"
run 9000 --dev-at 1000 --dev-open "chan:frontpage|supersede|supersede2"
expect "a new link's lookup doesn't wait behind ones the pointer left" "DEVSUPERSEDE true"
LOGIN="tester:pw:Tester,Alt Character" run 9000 --dev-tabs 2 --dev-lookups
expect "tabs don't stop each other's preview lookups" "DEVLOOKUP tab 0"
expect "(the other one)" "DEVLOOKUP tab 1"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|sharedmenu:Stranger|sharedmenu:Tester|sharedmenu:Bestie"
expect "Shared Channels is greyed for someone in none of your channels" "DEVSHAREDITEM true false"
expect "and not on your own name" "DEVSHAREDITEM false false"
expect "it opens a member's channels" "DEVSHARED true 1"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|frames:_|frames:#frontpage"
expect "a switch draws its first frame at the newest message" "DEVFRAME 0 #frontpage true"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|menureopen"
expect "a second right-click opens the menu again" "DEVMENUREOPEN true Grumpy Cat"

run 9000 --dev-at 1000 --dev-open "chan:frontpage|stillhover"
expect "no preview for a link that came under a still pointer" "DEVSTILL before false"
expect "until the pointer moves" "DEVSTILL after true"

run 14000 --dev-at 1000 --dev-open "chan:frontpage|animcycle:8"
expect "an animated GIF preview animates after dropped loads" "advancing true"

run 14000 --dev-at 1000 --dev-open "chan:frontpage|animcycle:still"
expect "an animated preview after a still one animates" "advancing true"

run 9000 --dev-at 1000 --dev-open "bigimage"
expect "an image past 25 MB fails" "DEVBIGIMAGE error"
sent=$(sed -n 's/^huge sent \([0-9]*\) MB$/\1/p' "$dir/mock.log")
[ "${sent:-128}" -lt 96 ] && verdict "and stops downloading" 1 || verdict "and stops downloading" 0 "${sent:-?} MB sent"

LOGIN="tester:pw:Tester,Alt Character" SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": true}' run 14000 --dev-tabs 2 --dev-at 1000 --dev-open "profile:Bestie|wait|wait|wait|profilecheck"
if [ "$(grep -c "DEVPROFILE" "$dir/out")" = 2 ] && [ "$(grep "DEVPROFILE" "$dir/out" | sort -u | wc -l)" = 1 ] && grep -q "DEVPROFILE .* true" "$dir/out"; then
    echo "ok      tabs share one profile window"
else
    echo "FAILED  tabs share one profile window: $(grep DEVPROFILE "$dir/out" | tr '\n' ' ')"
    failed=1
fi

SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": true}' run 8000 --dev-at 1000 --dev-open "settings|settingscheck"
expect "Settings in its own window blocks the others" "DEVSETTINGSMODAL 2 false"

before='{ printf "{\"hidden_users\": [\"Pest 0\""; for i in $(seq 299); do printf ", \"Pest %d\"" $i; done; echo "]}"; } > $dir/config/fcq/shared.json'
run 8000 --dev-at 1000 --dev-open "settings:Hidden|hiddencheck"
before=
expect "the hidden users list makes only the rows it shows" "DEVHIDDEN 300 made true"

before='echo "{\"hidden_users\": [\"Pest 0\", \"Pest 1\", \"Pest 2\", \"Pest 3\", \"Pest 4\"]}" > $dir/config/fcq/shared.json'
run 8000 --dev-at 1000 --dev-open "settings:Hidden|hiddencols|hiddenx|hiddencheck"
before=
expect_re "hidden users fill more than one column when the page is wide" "DEVHIDDENCOLS ([2-9]|[1-9][0-9]) ([2-9]|[1-9][0-9])$"
expect "the X unhides a name" "DEVHIDDEN 4 made true"

before='echo "{\"hidden_users\": [\"Pest 0\", \"Pest 1\", \"Pest 2\"]}" > $dir/config/fcq/shared.json'
run 8000 --dev-at 1000 --dev-open "settings:Hidden|unhideall|hiddencheck"
before=
expect "Unhide All asks first" "DEVUNHIDEALL true"
expect "and then unhides everyone" "DEVHIDDEN 0 made true"

run 6000 --dev-at 1000 --dev-open "setstatus:away:brb:0|setstatus:away:brb:30|setstatus:away:brb:0|setstatus:busy:brb:0"
expect "the same status with a timer sets only the timer" "DEVTIMER true"
[ "$(grep -c '^received STA' "$dir/mock.log")" = 2 ] && verdict "a repeated status sends no second STA" 1 || verdict "a repeated status sends no second STA" 0 "$(grep -c '^received STA' "$dir/mock.log") sent"
run 6000 --dev-at 1000 --dev-open "setstatus:away:brb:30|post:/status busy later|timer"
expect "/status ends a running reset timer" "DEVTIMER false"

wrap="env FCQ_RELEASES=http://127.0.0.1:8722/repos/fcq/fcq/releases/latest" run 6000 --dev-at 2000 --dev-open "updatecheck|settings:General"
expect "a newer release is told of" 'DEVUPDATE {"version":"99.0.0","page":"http://127.0.0.1:8722/release"}'
expect "the update switch shows where FCQ checks" "DEVSETTINGS General 5"
run 6000 --dev-at 1000 --dev-open "settings:General"
if [ -n "$win" ]; then
    expect "the update switch is there, as releases are known" "DEVSETTINGS General 5"
else
    expect "no update switch where FCQ doesn't check" "DEVSETTINGS General 4"
fi

second=1 run 8000 --dev-at 500 --dev-open "watchwindow|maximize"
second=
echo "second start: exit $(cat "$dir/second.rc" 2>/dev/null)" >> "$dir/out"
expect "a second start on the same settings exits at once" "second start: exit 0"
expect "and asks the first to show" "DEVSHOWN"
expect "the first was maximized" "DEVVISIBILITY 4"
refute "and stays so (show() would unmaximize)" "DEVVISIBILITY 2"

run 8000 --dev-at 1000 --dev-open settingproblems
expect "refused settings are named, not saved" "DEVPROBLEMS address  folder saved=[]"
run 8000 --dev-at 1000 --dev-open "chan:frontpage|convdefault|convshow"
expect "a character's Default follows the channel's all-characters value" "DEVCONVDEFAULT [] true"

FCQ_MOCK_LOAD=1 run 40000 --dev-at 5000 --dev-open "chan:frontpage|members|members|bystatus|members|members|members"
if [ "$(grep -c "DEVMEMBERS true [1-9]" "$dir/out")" = 5 ]; then
    echo "ok      member lists updated row by row match a rebuild"
else
    echo "FAILED  member lists updated row by row match a rebuild: $(grep DEVMEMBERS "$dir/out" | tr '\n' ' ')"
    failed=1
fi

run 11000 --dev-at 8000 --dev-open rowbuttons
expect "a sidebar row's buttons show on hover and take a click" "DEVROWBUTTONS true"
refute "and make no binding loop" "Binding loop"

run 12000 --dev-at 1500 --dev-open "profile:Bestie|profile:Nobody|profile:Bestie|profile:Grumpy Cat"
refute "switching profiles makes no script errors" "TypeError"

SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": true}' run 28000 --dev-at 3000 --dev-open "profile:Bestie|winpreview:profile|winpreview:main|winpreview:profile|closeprofile|winpreview:check"
SETTINGS=
expect "a preview from a profile window shows in that window" "DEVWINPREVIEW true true true false"
expect "the chat's link takes it over: one preview, in the chat's window" "DEVWINPREVIEW true true true true"
expect "closing the window ends its preview" "DEVWINPREVIEW false false false"

SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": true}' run 14000 --dev-at 1500 --dev-open "adlog:Bestie|adlogclose|adlog:Bestie|adlogclose|adlog:Bestie|adlogsize"
SETTINGS=
expect "the ad log window opens as large again after closing" "DEVADLOG 700 600"

run 9000 --dev-at 1500 --dev-open snippetcycle
expect "a saved snippet is added once" "DEVSNIPPETS added 1"
expect "a deleted snippet is gone" "DEVSNIPPETS deleted 0"
run 9000 --dev-at 1500 --dev-open snippetmove
expect "a snippet moved to the character's own lands before an unsaved one, and deletes as itself" "DEVSNIPPETMOVE mine,shared,draft left mine"

run 8000 --dev-at 1000 --dev-open profile:Bestie --dev-profile "compare:Tester;where;compare:Tester"
expect "kink comparison changes in place" "in place true"
expect "kinks are compared" "PROFILE compared 7 "
expect "info rows get their match colors" "matched 2=maybe,3=maybe,15=no,24=maybe,41=fave in place true"
cp -r "$dir/cache" "$dir/kept-cache"
before='cp -r "$dir/kept-cache" "$dir/cache"' run 4000 --dev-at 1000 --dev-open memo:Bestie
expect "the memo is known after a restart" "DEVMEMO Simulated memo text."
before='cp -r "$dir/kept-cache" "$dir/cache"' LOGIN=other:pw:Tester run 4000 --dev-at 1000 --dev-open memo:Bestie
before=
expect "another account doesn't get it" "DEVMEMO none"

run 14000 --dev-at 1000 --dev-open profile:Bestie --dev-profile "toggle:0;reload;tab:3;where;where;more;where;kept;gbox;toggle:m1:0;gbox"
expect "a reload keeps opened collapses" "PROFILE kept 1 "
expect "more guestbook posts keep the delegates" "posts 6 same true"
expect "guestbook collapses start closed" "PROFILE guestbook m1:0=false"
expect "and open in place" "PROFILE guestbook m1:0=true"
# The mock sends inline images 1.5 s late.
run 10000 --dev-at 1000 --dev-open profile:Quirky --dev-profile "where;where;where;where;images;reveal;where;where;where;where;images"
expect "an inline image loads, a hidden one offers a button" "PROFILE images true,hidden"
expect "which shows it" "PROFILE images true,true"

wrap="env FCQ_DEV_NO_LISTEN=1" run 6000 --dev-at 1500 --dev-open "console|consoletext"
expect "a start that can't listen says so in the console" "FCQ couldn't create its socket. Starting FCQ again"
run 6000 --dev-at 1500 --dev-open "console|consoletext"
refute "and a normal start doesn't" "couldn't create its socket"
run 11000 --dev-at 1000 --dev-open profile:Bestie --dev-profile "kinks:start;kinktoggle;kinks:toggled;expandall;kinks:collapsed;expandall;kinks:expanded;headkey"
expect "custom kinks start expanded (the setting's default)" "PROFILE kinks start true,true"
expect "one toggled custom kink closes alone" "PROFILE kinks toggled false,true"
expect "Collapse closes them all" "PROFILE kinks collapsed false,false"
expect "Expand opens them all again, toggled or not" "PROFILE kinks expanded true,true"
expect_re "a profile heading is focusable, named, and Enter toggles it" "PROFILE headkey true name .+ expanded ([0-9]+) -> ([0-9]+)"

run 9000 --dev-at 1000 --dev-open profile:Bestie --dev-profile "image;where;where;where;where;where;viewer"
expect "a gallery GIF loops (the mock's lasts 1.44 s)" "PROFILE viewer true true"

SETTINGS="{\"notifications\": false, \"play_sound\": false, $bigtext}" run 12000 --dev-at 1000 --dev-open profile:Bestie --dev-profile "where;where;where;where;where;key:16777233;where;key:16777232;where"
expect_re "End scrolls the profile to its end" "PROFILE Bestie tab 0 y ([1-9][0-9]*) x 0 of \\1\\b"
expect_re "Home scrolls the profile back" "PROFILE Bestie tab 0 y 0 x 0 of [1-9]"

wrap="env FCQ_STATIC=http://127.0.0.1:8722/hang/" run 4000 --dev-at 1000 --dev-open profile:Bestie
verdict "quitting while images load ends cleanly" $((rc == 0)) "status $rc"

SETTINGS=$over run 12000 --dev-open restart
expect "restart offered" "DEVRESTART offered inline"
expect "restarted with the new setting" "DEVRESTART started with true cache 500 pending none"
SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": true}' run 12000 --dev-open restart
expect "with separate windows the restart prompt is a window" "DEVRESTART offered window"
expect "and restarts" "DEVRESTART started with true cache 500 pending none"

SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": false}' run 16000 --select @bestie --dev-at 2500 --dev-open "none|logs|logname" --dev-profile where
expect "a name in the log viewer opens that profile" "PROFILE Bestie"
ls "$dir/data/fcq" "$dir/cache/fcq" >> "$dir/out" 2>&1
expect "the logs were kept in FCQ's store" "logs.sqlite3"
SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": false}' run 26000 --select @bestie --dev-at 1500 \
    --dev-open "none|none|none|logs|logsearch:minute|logstate|logsgoto:0|logstate|logsback|logstate|logsall|logstate|logsearch:|logstate|lognames"
expect "a search lists the conversation's matching lines" 'DEVLOGSTATE 1 false false Tester/bestie 1 "Hey you! Got a minute?"'
expect "a match shows in its day" 'DEVLOGSTATE 1 false true Tester/bestie 2 "Hey you! Got a minute?"'
verdict "every log has it once" "$([ "$(grep -cF 'DEVLOGSTATE 1 false false Tester/bestie 1' "$dir/out")" = 3 ] && echo 1 || echo 0)"
expect "a cleared search reads the conversation again" 'DEVLOGSTATE 0 false true Tester/bestie 2'
expect_re "names in the log viewer have their gender's colour" 'DEVLOGNAMES (.* )?Bestie=#[0-9a-f]{6}'
before=seed_bob
SETTINGS='{"notifications": false, "play_sound": false, "bring_over_asked": true, "log_backend": "folder", "separate_windows": false}' run 40000 --dev-at 1500 \
    --dev-open "none|none|logs|logsopen:Tester/bob|logstate|logdays|logssort:1|logdays|logssort:2|logdays|logstop|logstate|logssort:0|logsdayrow:3|logstop|logstate|logsearch:lighthouse|logdays|logstate|logsgoto:1|logstate|logsback|logsdayrow:3|logstate"
before=
expect "a conversation opens on All, where it left off" 'DEVLOGSTATE 0 false true Tester/bob 30 "line 0 of day 5"'
expect "days list newest first, under All" "DEVLOGDAYS All 26 25 24 23 22"
expect "by size and by long posts (both the roleplay days here)" "DEVLOGDAYS All 25 23 26 24 22"
expect "All reads on into the day before at the top, the view staying put" 'DEVLOGSTATE 0 false true Tester/bob 60 "A long post.'
expect "(its start still at the top)" 'top "line 0 of day 5"'
expect "a day picked shows alone" 'DEVLOGSTATE 0 false true Tester/bob 30 "line 0 of day 3" top "line 0 of day 3" marked - at - all false row 3'
expect "while searching, the days with matches" "DEVLOGDAYS All:3 26:1 24:1 22:1"
expect "the matching lines, newest first, under All" 'DEVLOGSTATE 3 false false Tester/bob 3 "line 7 of day 5 by the lighthouse"'
expect "(All picked)" 'all true row 0'
expect "a match's day shows alone" 'DEVLOGSTATE 3 false true Tester/bob 30 "line 0 of day 3"'
expect "(marked in the middle)" 'marked "line 15 of day 3 by the lighthouse" at middle all false'
expect "a day picked while searching opens at its match" 'marked "line 7 of day 1 by the lighthouse"'
before=seed_bob
SETTINGS='{"notifications": false, "play_sound": false, "bring_over_asked": true, "log_backend": "folder", "separate_windows": false}' run 40000 --dev-at 1500 \
    --dev-open "none|none|logs|logstype:conv:ki|logstate|logstype:conv:bo|logsdayrow:2|logstype:days:al|logstate|logsscope:2|logsearch:lighthouse|logsconvs|logsopen:Alt/bob|logsconvs|logsgoto:0|logstate|logsearch:|logsconvs|logstate|logsscope:1|logsearch:keeper|logsconvs"
before=
expect "typing in the conversation list goes to the first name starting so" "DEVLOGSTATE 0 false true Tester/kit o"
expect "and in the day list (All: the newest day's end)" 'DEVLOGSTATE 0 false true Tester/bob 30 "line 0 of day 5"'
expect "every log lists each character's conversations with matches" "DEVLOGCONVS Tester 2: Bob (as Alt):1 | Bob (as Tester):3"
expect "opening another character's switches to it" "DEVLOGCONVS Alt 2: Bob (as Alt):1 | Bob (as Tester):3"
expect "and shows its match" 'DEVLOGSTATE 4 false true Alt/bob 3 "hello Bob" top "hello Bob" marked "the lighthouse keeper waved"'
expect "a cleared search stays on that character's logs" 'DEVLOGSTATE 0 false true Alt/bob 3 "hello Bob"'
expect_re "(its conversations listed)" 'DEVLOGCONVS Alt 1: Bob([^:]|$)'
expect "a character's logs alone, no names of whose" "DEVLOGCONVS Alt 1: Bob:1"
SETTINGS='{"notifications": false, "play_sound": false, "separate_windows": false, "log_backend": "folder"}' run 16000 --select @bestie --dev-at 2500 --dev-open "none|logs|logname" --dev-profile where
expect "a name in the folder's log viewer opens that profile" "PROFILE Bestie"
find "$dir/config/fchat/data/Tester/logs" -name bestie >> "$dir/out" 2>&1
expect "the logs were kept in the folder" "logs/bestie"
seed_pages() {
    seed_bob
    d=$dir/config/fchat/data/Tester/logs
    printf '\003Zed' > "$d/zed.idx"
    { le $((1779451200 / 86400)) 2; le 0 5; } >> "$d/zed.idx"
    { record 1779451200 Zed "hi [eicon]wave[/eicon] [icon]Bob[/icon] [eicon]gone-for-good[/eicon]"; record 1779451260 Tester "[spoiler]psst[/spoiler]"; } > "$d/zed"
}
page_data() { sed -n 's/.*<script id="data" type="application\/octet-stream">\([^<]*\)<\/script>.*/\1/p' "$1" | base64 -d | gzip -dc; }
before=seed_pages
SETTINGS='{"notifications": false, "play_sound": false, "bring_over_asked": true, "log_backend": "folder", "separate_windows": false, "clock": "24"}' run 40000 --dev-at 1500 \
    --dev-open "none|none|logs|logsopen:Tester/zed|logsask:conversation|logsask:character|logsexport:conversation:fcq|none|logsopen:Tester/bob|logsdayrow:3|logsexport:day:fcq|none|logsexport:character:fcq|none|logscancel:character|none"
before=
expect "the format question has FCQ's pages picked" "DEVFORMAT fcq true f30 false txt false"
expect "an FCQ page of a conversation" "DEVEXPORTED Saved Tester and Zed (FCQ).html to"
expect "counting its (e)icons" "DEVPROGRESS Exporting: (e)icons 5 of 5"
page="$dir/downloads/Tester and Zed (FCQ).html"
{ page_data "$page"; echo; grep -o "img-src [^;]*;" "$page"; page_data "$page" | grep -o '"e:gone-for-good":"' | wc -l | sed 's/^ */GONE /'; } >> "$dir/out" 2>&1
expect "is titled and dated by its days" '"title":"Tester and Zed"'
expect "holds its eicons" '"e:wave":"data:image/gif;base64,'
expect "and avatars" '"a:bob":"data:image/png;base64,'
expect "and nothing that couldn't be had" "GONE 0"
expect "nor loads anything" "img-src data:;"
expect "a day's page" "DEVEXPORTED Saved Tester and Bob - 2026-05-24 (FCQ).html to"
page="$dir/downloads/Tester and Bob - 2026-05-24 (FCQ).html"
{ page_data "$page"; echo; grep -o "img-src [^;]*;" "$page"; } | sed 's/^/DAYPAGE /' >> "$dir/out" 2>&1
expect "is that day alone" '"single":true'
expect "a private one embeds its avatars too" "DAYPAGE img-src data:;"
expect "all logs as a ZIP of pages" "DEVEXPORTED Saved Tester (FCQ).zip to"
for f in index.html "Tester and Bob.html" "Tester and Zed.html"; do
    grep -a -q -F "$f" "$dir/downloads/Tester (FCQ).zip" && echo "ZIPPED $f" >> "$dir/out"
done
expect "with an index" "ZIPPED index.html"
expect "and each conversation's page" "ZIPPED Tester and Zed.html"
expect "a cancelled export says so" "DEVEXPORTED Export cancelled"
ls -a "$dir/downloads" | grep -c "\.part" | sed 's/^/PARTS /' >> "$dir/out"
expect "and leaves nothing behind" "PARTS 0"
browser=$(command -v chromium-browser || command -v chromium || command -v google-chrome || true)
if [ -n "$browser" ] && [ -z "$win" ]; then
    page="$dir/downloads/Tester and Zed (FCQ).html"
    "$browser" --headless=new --no-sandbox --disable-gpu --user-data-dir="$dir/browser" --virtual-time-budget=5000 --dump-dom "file://$(printf '%s' "$page" | sed 's/ /%20/g')" > "$dir/page.dom" 2>/dev/null
    grep -o 'class="m k[0-9][^"]*"' "$dir/page.dom" | wc -l | sed 's/^ */ROWS /' >> "$dir/out"
    grep -o 'data-k="e:wave"[^>]*src="data:image/gif\|\[eicon:gone-for-good\]' "$dir/page.dom" | sort -u >> "$dir/out"
    expect "a browser shows the page's messages" "ROWS 2"
    expect "with its eicons" 'data-k="e:wave"'
    expect "and the missing one by name" "[eicon:gone-for-good]"
else
    skip browser "a browser shows an FCQ page: no Chromium here"
fi
before='seed_pages; mkdir -p "$dir/cache"; : > "$dir/cache/fcq"'
SETTINGS='{"notifications": false, "play_sound": false, "bring_over_asked": true, "log_backend": "folder", "separate_windows": false, "clock": "24"}' run 20000 --dev-at 1500 \
    --dev-open "none|none|logs|logsopen:Tester/zed|logsask:conversation|logsexport:conversation:fcq|none"
before=
expect "an unusable cache folder is reported" "images aren't cached on disk"
expect "and the export still embeds avatars" "DEVEXPORTED Saved Tester and Zed (FCQ).html to"
page_data "$dir/downloads/Tester and Zed (FCQ).html" | grep -o '"a:bob":"data:image/png;base64,' | sed 's/^/NOCACHE /' >> "$dir/out"
expect "downloaded, with no disk cache to read them from" 'NOCACHE "a:bob":"data:image/png;base64,'
rec3='printf "\000\361\123\145\000\003Bob\002\000hi\015\000"'
before='d=$dir/config/fchat/data/Other/logs; mkdir -p $d
    { '"$rec3"'; printf "\001\002\003"; } > $d/bob
    printf "\003bob\333\114\000\000\000\000\000" > $d/bob.idx'
asked='"notifications": false, "play_sound": false, "bring_over_asked": true'
SETTINGS="{$asked, \"log_backend\": \"folder\"}" run 6000 --dev-at 3000 --dev-open fixlogs
expect "the viewer's browser is on the folder" "DEVFIX folder true"
expect "Fix logs refuses a character that is online here" "DEVFIX Tester is online."
expect "Fix logs tells it fixed another's" "DEVFIX Fixed the logs of Other."
printf 'SIZE %s\n' $(wc -c < "$dir/config/fchat/data/Other/logs/bob") >> "$dir/out" 2>&1
expect "and the damaged tail is gone" "SIZE 15"
printf 'BACKUPSIZE %s\n' $(cat "$dir/config/fchat/data/Other/logs-backup/"*/bob | wc -c) >> "$dir/out" 2>&1
expect "and the original is kept outside logs" "BACKUPSIZE 18"
SETTINGS="{$asked, \"log_backend\": \"store\"}" run 6000 --dev-at 3000 --dev-open fixlogs
expect "on FCQ's store it isn't offered" "DEVFIX folder false"
SETTINGS="{$asked, \"log_backend\": \"store\"}" run 30000 --select @bestie --dev-at 3000 --dev-open "settings:Logs|logsactions|click:useFolderAgain|plan:exportlogs|click:importFromFChat|plan:bringover|text:storeLine|text:backupLine"
expect "on the store: where, and the three actions" "DEVLOGS Logs are kept in FCQ's format | importFromFChat,exportToFChat,useFolderAgain"
expect "using the folder again plans a backup of the store" '"kind":"folder"'
expect "and it's a copy to choose, from the folder found" '"logs":"copy"'
expect "the store's size is an upper bound, worked out from a sample" "DEVTEXT FCQ's store needs at most about"
expect "and the backup's is a ZIP's" "DEVTEXT The backup takes about"
SETTINGS="{$asked, \"log_backend\": \"store\", \"separate_windows\": true}" run 15000 --select @bestie --dev-at 3000 --dev-open "settings:Logs|click:useFolderAgain|windowinfo:exportlogs"
expect "with separate windows, a dialog over Settings is modal too (else it takes no clicks)" "modality: 2 Settings modality: 2 dialog modal: true"
SETTINGS="{$asked, \"log_backend\": \"folder\"}" run 14000 --select @bestie --dev-at 3000 --dev-open "settings:Logs|logsactions|click:copyToStore|plan:bringover"
expect "on the folder: where, and the one action" "DEVLOGS Logs are kept in F-Chat's folder $dir/config/fchat/data | copyToStore"
expect "copying is planned from the current folder" '"kind":"import","folder":"'$dir'/config/fchat/data","logs":"copy"'
before=

before='d=$dir/config/fchat/data/Tester; mkdir -p $d/logs $d/settings
    printf "\000\361\123\145\000\003Bob\002\000hi\015\000" > $d/logs/bob
    printf "\003bob\333\114\000\000\000\000\000" > $d/logs/bob.idx
    echo "{\"channels\": [], \"private\": [\"Pal\"]}" > $d/settings/pinned'
run 6000 --dev-bring later
expect "the first start asks, with the folder found" "DEVBRING dialog true waiting true folders config/fchat/data boxes"
expect "with the choices for the logs and the settings" "keepLogs,copyLogs,importPins"
expect "and Not now lets the logins go on" "DEVBRING after Not now, waiting false"
grep log_ "$dir/config/fcq/settings.json" >> "$dir/out" 2>&1
expect "someone already logging into F-Chat's folder stays there until they choose" '"log_backend": "folder"'
run 12000 --dev-bring go
expect "keeping the folder offers no backup" "DEVBRING backup box false"
expect "Continue keeps the folder for logs" "DEVBRING notice Logs are kept in $dir/config/fchat/data from now on"
expect "and brings the settings over" "Settings brought over: 1 pinned or recent conversation"
expect "and the logins go on after" "DEVBRING done, waiting false"
grep log_ "$dir/config/fcq/settings.json" >> "$dir/out" 2>&1
expect "the folder is the backend" '"log_backend": "folder"'
refute "F-Chat's own folder isn't written as a setting" '"log_directory": "/'
ls "$dir/config/fcq/characters" >> "$dir/out" 2>&1
expect "and Tester's pin is kept" "Tester.json"
run 12000 --dev-bring copy
expect "copying offers a backup" "DEVBRING backup box true"
expect "Continue copies the logs and brings the settings over" "DEVBRING notice Copied"
expect "and says what was brought" "Settings brought over: 1 pinned or recent conversation"
expect "and where the old logs stay" "The old logs are still in $dir/config/fchat/data"
expect "and the backup" "Backup of the old logs: $dir/downloads/fchat-logs-"
grep log_ "$dir/config/fcq/settings.json" >> "$dir/out" 2>&1
expect "FCQ's store is the backend" '"log_backend": "store"'
ls "$dir/data/fcq" "$dir/cache/fcq" >> "$dir/out" 2>&1
expect "the logs are in FCQ's store" "logs.sqlite3"
SETTINGS='{"notifications": false, "play_sound": false, "bring_over_asked": true}' run 5000 --dev-bring later
expect "Don't ask again is kept" "DEVBRING dialog false waiting false"
folder_only=$before
before="$before"'; for d in data cache; do mkdir -p $dir/$d/fcq; : > $dir/$d/fcq/logs.sqlite3; done'
run 5000 --dev-bring later
expect "with the settings gone but a store there, nothing is asked" "DEVBRING dialog false waiting false"
grep log_ "$dir/config/fcq/settings.json" >> "$dir/out" 2>&1
expect "and the store stays the backend" '"log_backend": "store"'
before=$folder_only
plan='{"kind":"import","folder":"'$dir'/config/fchat/data","logs":"copy","choice":{"pins":true},"backup":true,"backupDir":"'$dir'/backups"}'
esc=$(printf '%s' "$plan" | sed 's/"/\\"/g')
before="$before"'; mkdir -p $dir/backups'
SETTINGS="{$asked, \"pending_bring_over\": \"$esc\"}" run 12000 --dev-bring watch
expect "a plan from Settings runs at the start" "DEVBRING notice Copied"
expect "and mentions its backup" "Backup of the old logs: $dir/backups/fchat-logs-"
ls "$dir/backups" | sed 's/^/BACKUPDIR /' >> "$dir/out" 2>&1
expect_re "which is a ZIP" "^BACKUPDIR fchat-logs-.*\.zip$"
SETTINGS="{$asked, \"log_backend\": \"folder\", \"pending_bring_over\": \"$esc\"}" run 12000 --dev-bring watch
expect "a copy from the folder backend runs" "DEVBRING notice Copied"
expect "and says logs are in the store from now on" "Logs are kept in FCQ's store from now on."
grep log_ "$dir/config/fcq/settings.json" >> "$dir/out" 2>&1
expect "the store is the backend after" '"log_backend": "store"'
plan='{"kind":"folder","folder":"'$dir'/elsewhere","backup":true,"backupDir":"'$dir'/backups"}'
esc=$(printf '%s' "$plan" | sed 's/"/\\"/g')
before="$before"'; mkdir -p $dir/elsewhere'
SETTINGS="{$asked, \"pending_bring_over\": \"$esc\"}" run 12000 --dev-bring watch
expect "using the folder again runs at the start" "DEVBRING notice Wrote"
expect "with the store's backup" "Backup of FCQ's store: $dir/backups/fcq-log-store-"
expect "and keeps logs in that folder from now on" "Logs are kept in $dir/elsewhere from now on"
grep log_ "$dir/config/fcq/settings.json" >> "$dir/out" 2>&1
expect "the folder is the backend" '"log_backend": "folder"'
expect "and it's named, as it isn't F-Chat's own" '"log_directory": "'$dir'/elsewhere"'
before=
run 14000 --select @bestie --dev-at 3000 --dev-open "settings:Logs|click:exportToFChat|accept:exportlogs|watchtransfer"
expect "Settings → Logs opens" "DEVSETTINGS Logs"
expect "an export runs while connected" "DEVTRANSFER Wrote"
expect "and tells where, with the backup of the store" "Backup of FCQ's store: $dir/downloads/fcq-log-store-"
find "$dir/config/fchat/data" "$dir/downloads" >> "$dir/out" 2>&1
expect "the folder has the logs in F-Chat's format" "Tester/logs/bestie.idx"
find "$dir/downloads" -name 'fcq-log-store-*.zip' | sed 's/^/STOREZIP /' >> "$dir/out" 2>&1
expect "the backup is a ZIP" "STOREZIP $dir/downloads/fcq-log-store-"
refute "without script errors" "ReferenceError"
refute "or type errors" "TypeError"

[ $failed = 0 ] && rm -rf "$dir"
exit $failed
