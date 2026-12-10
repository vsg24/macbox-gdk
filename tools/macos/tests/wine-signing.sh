#!/bin/sh
# Exercise signature handling without modifying a real Wine installation.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../../.." && pwd)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/macbox-signing.XXXXXX")
trap 'rm -rf "$fixture"' EXIT

prefix="$fixture/Source Build"
wine="$prefix/bin/wine"
loader="$prefix/lib/wine/x86_64-unix/wine"
app_wine="$fixture/Vendor.app/Contents/MacOS/wine"
mkdir -p "$fixture/bin" "$(dirname "$wine")" "$(dirname "$loader")" "$(dirname "$app_wine")"
touch "$wine" "$loader" "$app_wine"

cat > "$fixture/bin/codesign" <<'STUB'
#!/bin/sh
case "$1" in
    --verify) test -f "$2.signed" ;;
    -f) touch "$4.signed"; printf '%s\n' "$4" >> "$SIGNING_LOG" ;;
    *) exit 1 ;;
esac
STUB
chmod +x "$fixture/bin/codesign"
export PATH="$fixture/bin:$PATH"
export SIGNING_LOG="$fixture/signing.log"
helper="$root/tools/macos/wine-signing.sh"

# Builds without a separate preloader can still pass verification.
sh "$helper" --sign "$wine"
sh "$helper" --verify "$wine"
test "$(wc -l < "$SIGNING_LOG")" -eq 2

touch "$loader-preloader"
if sh "$helper" --verify "$wine" > "$fixture/verify.log" 2>&1; then
    echo "Verification accepted an unsigned preloader." >&2
    exit 1
fi
grep -q 'Wine launcher has no valid code signature: .*wine-preloader$' "$fixture/verify.log"
test ! -f "$loader-preloader.signed"
sh "$helper" --sign "$wine"
test -f "$loader-preloader.signed"
sh "$helper" --sign "$wine"
sh "$helper" --verify "$wine"
test "$(wc -l < "$SIGNING_LOG")" -eq 3

if sh "$helper" --sign "$app_wine" > "$fixture/verify.log" 2>&1; then
    echo "Signing accepted an unsigned vendor app launcher." >&2
    exit 1
fi
test ! -f "$app_wine.signed"
echo "Wine signing: preloader signed once and vendor app left untouched"
