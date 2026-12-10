#!/bin/sh
set -eu
repo=$(CDPATH='' cd -- "$(dirname -- "$0")/../../.." && pwd -P)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/macbox-prune.XXXXXX")
trap 'find -x "$fixture" -depth -delete' EXIT
export PRUNE_TEST_DARWIN_CACHE="$fixture/darwin"
export MACBOX_METAL_CACHE="$fixture/metal cache"
export PATH="$fixture/bin:$PATH"
archiver="$PRUNE_TEST_DARWIN_CACHE/com.codeweavers.CrossOver.wineloader/com.apple.gpuarchiver"
old="$MACBOX_METAL_CACHE/metal-cache-v2-old"
newest="$MACBOX_METAL_CACHE/metal-cache-v2-newest"
mkdir -p "$fixture/bin" "$archiver/gpuarchiver-old/nested" "$archiver/gpuarchiver-new" \
    "$archiver/unrelated" "$old" "$newest"
cat > "$fixture/bin/getconf" <<'GETCONF'
#!/bin/sh
printf '%s/\n' "$PRUNE_TEST_DARWIN_CACHE"
GETCONF
cat > "$fixture/bin/ps" <<'PS'
#!/bin/sh
printf '%s\n' "${PRUNE_TEST_PROCESS:-}"
PS
chmod +x "$fixture/bin/getconf" "$fixture/bin/ps"
ln -s "$archiver/unrelated" "$archiver/gpuarchiver-link"
touch "$archiver/gpuarchiver-old/nested/file" "$archiver/unrelated/keep"
touch -t 200001010000 "$archiver/gpuarchiver-old" "$old" \
    "$newest/pipelines.metallib.tmp.42" "$newest/unrelated.tmp.42"
touch "$newest/pipelines.metallib.tmp.43" "$newest/pipelines.metallib"
touch -t 200001020000 "$newest"

helper="$repo/tools/macos/prune-metal-caches.sh"
MACBOX_SKIP_CACHE_PRUNE=1 sh "$helper"
test -d "$archiver/gpuarchiver-old"
PRUNE_TEST_PROCESS='/tmp/WinMac/target/winmac.exe' MACBOX_SKIP_CACHE_PRUNE=0 sh "$helper"
test -d "$archiver/gpuarchiver-old"
PRUNE_TEST_PROCESS='/tmp/com.apple.gpuarchiver' MACBOX_SKIP_CACHE_PRUNE=0 sh "$helper"
test -d "$archiver/gpuarchiver-old"
MACBOX_SKIP_CACHE_PRUNE=0 sh "$helper"

test ! -e "$archiver/gpuarchiver-old"
test -d "$archiver/gpuarchiver-new"
test -L "$archiver/gpuarchiver-link"
test -f "$archiver/unrelated/keep"
test ! -e "$old"
test ! -e "$newest/pipelines.metallib.tmp.42"
test -f "$newest/pipelines.metallib.tmp.43"
test -f "$newest/pipelines.metallib"
test -f "$newest/unrelated.tmp.42"
printf '%s\n' 'Metal archive cleanup checks passed'
