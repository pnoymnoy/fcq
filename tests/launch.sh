#!/bin/sh
# A packaged build, as shipped (no dev hooks): it must still be running after 10 s and have printed
# no QML or plugin load errors.
# usage: tests/launch.sh <program> [args]
# CI's Qt setup exports its own Qt to every later step, but we don't want that for testing.
unset QT_PLUGIN_PATH QML2_IMPORT_PATH QML_IMPORT_PATH LD_LIBRARY_PATH
[ -z "${QT_ROOT_DIR:-}" ] || PATH=$(printf %s "$PATH" | tr : '\n' | grep -viF "$(cygpath -u "$QT_ROOT_DIR" 2>/dev/null || printf %s "$QT_ROOT_DIR")" | paste -sd:)
out=$(mktemp)
trap 'rm -f "$out"' EXIT
timeout 10 "$@" > "$out" 2>&1
rc=$?
cat "$out"
if [ $rc != 124 ]; then echo "FAILED  exited after less than 10 s (status $rc)"; exit 1; fi
if grep -qiE 'is not installed|failed to load|could not load|cannot load|QQmlApplicationEngine failed|qt\.qpa\.plugin|unavailable' "$out"; then
    echo "FAILED  load errors above"
    exit 1
fi
echo "ok      launched"
