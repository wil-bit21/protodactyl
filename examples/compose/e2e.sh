#!/usr/bin/env bash
set -euo pipefail

missing=""
[ -n "${ANDROID_HOME:-}" ] || missing="$missing ANDROID_HOME"
for tool in node git; do
  command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if ! command -v java >/dev/null 2>&1 && ! [ -x "${JAVA_HOME:-/nonexistent}/bin/java" ] && ! [ -x "${JAVA_HOME:-/nonexistent}/bin/java.exe" ]; then
  missing="$missing java"
fi
if [ -n "$missing" ]; then
  echo "e2e needs these, which are missing:$missing" >&2
  exit 1
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_adapter="$(cd "$here/../../adapters/compose" && pwd)"
protodactyl_bin="${PROTODACTYL_BIN:-protodactyl}"

work="$(mktemp -d "${TMPDIR:-/tmp}/protodactyl e2e compose.XXXXXX")"
app="$work/examples/compose"

cleanup() {
  if [ -f "$app/gradlew" ]; then
    (cd "$app" && sh ./gradlew --stop >/dev/null 2>&1) || true
  fi
  cd / || true
  rm -rf "$work" || echo "warning: could not remove $work" >&2
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

copy_tree() {
  mkdir -p "$2"
  (cd "$1" && tar --exclude=.gradle --exclude=.kotlin --exclude=build --exclude=.protodactyl --exclude=local.properties -cf - .) | (cd "$2" && tar -xf -)
}

echo "e2e work folder: $work"
copy_tree "$here" "$app"
copy_tree "$repo_adapter" "$work/adapters/compose"

cd "$app"

compare_clean() {
  local out="$1"
  local code=0
  "$protodactyl_bin" compare --all --target compose --json >"$out" || code=$?
  if [ "$code" -ne 0 ]; then
    echo "clean compare exited $code, expected 0" >&2
    cat "$out" >&2
    exit 1
  fi
  node e2e/check.mjs clean "$out"
}

start=$SECONDS
compare_clean "$work/clean.json"
echo "clean compare: ok ($((SECONDS - start))s)"

start=$SECONDS
compare_clean "$work/clean-again.json"
echo "second clean compare: ok ($((SECONDS - start))s)"

"$protodactyl_bin" scaffold compose promo-banner --json >"$work/scaffold.json"
node e2e/fill-scaffold.mjs app/src/test/kotlin/protodactyl/PromoBannerProtodactylTest.kt PromoBanner
sh ./gradlew :app:testDebugUnitTest --console=plain
"$protodactyl_bin" import compose promo-banner --json >"$work/import.json"
node e2e/check.mjs import "$work/import.json"
"$protodactyl_bin" validate --json >/dev/null
"$protodactyl_bin" render promo-banner --out "$work/promo.png" --json >/dev/null
test -s "$work/promo.png"
echo "import round trip: ok"

git apply e2e/inject-bug.patch

bug_code=0
"$protodactyl_bin" compare login --target compose --json >"$work/bug.json" || bug_code=$?
if [ "$bug_code" -ne 3 ]; then
  echo "bug compare exited $bug_code, expected 3" >&2
  cat "$work/bug.json" >&2
  exit 1
fi
node e2e/check.mjs bug "$work/bug.json"
echo "bug compare: ok"

git apply -R e2e/inject-bug.patch
revert_code=0
"$protodactyl_bin" compare login --target compose --json >"$work/reverted.json" || revert_code=$?
if [ "$revert_code" -ne 0 ]; then
  echo "compare after reverting the bug exited $revert_code, expected 0" >&2
  cat "$work/reverted.json" >&2
  exit 1
fi
echo "revert compare: ok"

git apply e2e/inject-colour-bug.patch
colour_code=0
"$protodactyl_bin" compare login --target compose --json >"$work/colour-bug.json" || colour_code=$?
if [ "$colour_code" -ne 3 ]; then
  echo "colour bug compare exited $colour_code, expected 3" >&2
  cat "$work/colour-bug.json" >&2
  exit 1
fi
node e2e/check.mjs colour-bug "$work/colour-bug.json"
echo "colour bug compare: ok"

git apply -R e2e/inject-colour-bug.patch
