#!/bin/sh
# Stands in for yidam in the tests. A test links it into `.yidam/bin`, and writes what it says beside the link.
here=$(dirname "$0")
echo "$@" > "$here/args"
[ -f "$here/stderr" ] && cat "$here/stderr" >&2
cat "$here/report.json"
exit "$(cat "$here/code")"
