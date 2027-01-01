#!/bin/sh
# Says again what the real yidam said of the example project.
for last; do :; done
case "$1" in derive) file=derive.json ;; *) file="$1/${last#--node=}.json" ;; esac
cat "$(dirname "$0")/said/$file" || exit 2
# The example has findings, so its check fails.
[ "$1" != derive ]
