#!/bin/sh
# Reclaim abandoned GPU archive work and stale MacBox binary archives.
[ "${MACBOX_SKIP_CACHE_PRUNE:-0}" != 1 ] || exit 0

# These temporary directories are shared with other Wine launches. If we
# cannot tell whether an archive writer is running, defer cleanup.
processes=$(ps -x -o comm=) || exit 0
if printf '%s\n' "$processes" | grep -Eq '(^|[/\\])((com\.apple\.)?gpuarchiver|(gdk-run|winmac)\.exe)[[:space:]]*$'; then
    exit 0
fi

darwin_cache=$(getconf DARWIN_USER_CACHE_DIR 2>/dev/null) || darwin_cache=
if [ -n "$darwin_cache" ] && [ -d "$darwin_cache" ]; then
    for root in \
        "${darwin_cache%/}/com.codeweavers.CrossOver.wineloader/com.apple.gpuarchiver" \
        "${darwin_cache%/}/com.apple.gpuarchiver"; do
        [ -d "$root" ] && [ ! -L "$root" ] || continue
        find "$root" -mindepth 1 -maxdepth 1 -type d -name 'gpuarchiver-*' -mmin +1 \
            -exec sh -c 'find -x "$@" -depth -delete' sh {} +
    done
fi

metal_cache="${MACBOX_METAL_CACHE:-$HOME/Library/Caches/macbox-gdk/metal-cache}"
[ -d "$metal_cache" ] && [ ! -L "${metal_cache%/}" ] || exit 0
metal_cache=$(CDPATH='' cd -- "$metal_cache" && pwd -P) || exit 0
checkout=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd -P) || exit 1
case "$metal_cache/" in
    "$checkout/"*) exit 0 ;;
esac

# Keep the newest variant even if all variants are older than a week.
newest=
for variant in "$metal_cache"/metal-cache-v2-*; do
    [ -d "$variant" ] && [ ! -L "$variant" ] || continue
    if [ -z "$newest" ] || [ "$variant" -nt "$newest" ]; then
        newest=$variant
    fi
done
find "$metal_cache" -mindepth 1 -maxdepth 1 -type d -name 'metal-cache-v2-*' -mtime +7 \
    -exec sh -c '
        newest=$1
        shift
        for variant do
            [ "$variant" = "$newest" ] || find -x "$variant" -depth -delete
        done
    ' sh "$newest" {} +
find "$metal_cache" -mindepth 1 -maxdepth 2 -type f -name '*.metallib.tmp.*' -mmin +10 -delete
