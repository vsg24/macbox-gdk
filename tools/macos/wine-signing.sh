#!/bin/sh
# MetalFX temporal upscaling requires a signed Wine launch process.
set -eu

mode=$1
wine=$2
loader="$(dirname "$wine")/../lib/wine/x86_64-unix/wine"
rc=0

for launcher in "$wine" "$loader" "$loader-preloader"; do
    [ -f "$launcher" ] || continue
    codesign --verify "$launcher" 2>/dev/null && continue
    if [ "$mode" = --sign ]; then
        case "$(/bin/realpath "$launcher")" in
            *.app/Contents/*) ;;
            *) codesign -f -s - "$launcher" >/dev/null && continue ;;
        esac
    fi
    printf 'Wine launcher has no valid code signature: %s\n' "$launcher" >&2
    rc=1
done

exit "$rc"
