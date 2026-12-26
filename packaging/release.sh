#!/bin/sh
# usage: packaging/release.sh check | tested | upload <files>
set -eu
case $1 in
check)
    v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
    [ "${GITHUB_REF_NAME#v}" = "$v" ] || { echo "tag $GITHUB_REF_NAME, Cargo.toml says $v" >&2; exit 1; }
    ! grep -q 'RELEASES: &str = ""' core/src/branding.rs || { echo "branding::RELEASES is empty" >&2; exit 1; }
    ;;
tested)
    [ "$(gh run list -w "$GITHUB_WORKFLOW" -b main -e push -c "$GITHUB_SHA" -s success --json databaseId -q length)" -gt 0 ] && echo true || echo false
    ;;
upload)
    shift
    gh release view "$GITHUB_REF_NAME" >/dev/null 2>&1 || gh release create "$GITHUB_REF_NAME" --draft --generate-notes || true
    [ "$(gh release view "$GITHUB_REF_NAME" --json isDraft -q .isDraft)" = true ] || { echo "$GITHUB_REF_NAME is published: a correction needs a new version" >&2; exit 1; }
    gh release upload "$GITHUB_REF_NAME" "$@" --clobber
    ;;
esac
