#!/bin/sh
# Stands in for yidam in the tests. A test links it into `.yidam/bin`, and writes what it says beside the link: in
# `<command>.json`, or else in `report.json`.
here=$(dirname "$0")
echo "$@" > "$here/args"
echo "$@" > "$here/$1.args"
[ -f "$here/stderr" ] && cat "$here/stderr" >&2
if [ -f "$here/$1.json" ]; then cat "$here/$1.json"; else cat "$here/report.json"; fi
exit "$(cat "$here/code")"
