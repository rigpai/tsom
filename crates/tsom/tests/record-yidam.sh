#!/bin/sh
# Stands in front of the real yidam, and keeps its reports for `replay-yidam.sh`. Its warnings name this computer's
# folders, so they are left out.
for last; do :; done
case "$1" in
derive) file=derive.json ;;
# What the writer looked for is no name for a file as it is.
retrieve) file="$1/$(printf %s "$last" | tr -c 'a-zA-Z0-9' -).json" ;;
*) file="$1/${last#--node=}.json" ;;
esac
mkdir -p "$(dirname "$TSOM_RECORD_TO/$file")"
"$TSOM_RECORD_WITH" "$@" > "$TSOM_RECORD_TO/$file" 2> /dev/null
code=$?
cat "$TSOM_RECORD_TO/$file"
exit "$code"
