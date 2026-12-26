#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_adapter="$(cd "$here/../../adapters/flutter" && pwd)"
protodactyl_bin="${PROTODACTYL_BIN:-protodactyl}"
flutter_bin="${PROTODACTYL_FLUTTER:-flutter}"
export FLUTTER_SUPPRESS_ANALYTICS=true
export CI=1

work="$(mktemp -d "${TMPDIR:-/tmp}/protodactyl e2e flutter.XXXXXX")"

cleanup() {
  rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

copy_tree() {
  mkdir -p "$2"
  (cd "$1" && tar --exclude=.dart_tool --exclude=build --exclude=.protodactyl -cf - .) | (cd "$2" && tar -xf -)
}

echo "e2e work folder: $work"
app="$work/examples/flutter"
copy_tree "$here" "$app"
copy_tree "$repo_adapter" "$work/adapters/flutter"
rm -f "$work/adapters/flutter/pubspec.lock"

cd "$app"
"$flutter_bin" pub get --suppress-analytics

clean_code=0
"$protodactyl_bin" compare --all --target flutter --json >"$work/clean.json" || clean_code=$?
if [ "$clean_code" -ne 0 ]; then
  echo "clean compare exited $clean_code, expected 0" >&2
  cat "$work/clean.json" >&2
  exit 1
fi
node e2e/check.mjs clean "$work/clean.json"
echo "clean compare: ok"

"$protodactyl_bin" scaffold flutter promo-banner --json >"$work/scaffold.json"
node e2e/fill-scaffold.mjs test/protodactyl/promo_banner_protodactyl_test.dart PromoBanner package:protodactyl_example_flutter/app.dart package:protodactyl_example_flutter/promo.dart
"$flutter_bin" analyze --suppress-analytics
"$flutter_bin" test --suppress-analytics
"$protodactyl_bin" import flutter promo-banner --json >"$work/import.json"
node e2e/check.mjs import "$work/import.json"
"$protodactyl_bin" validate --json >/dev/null
"$protodactyl_bin" render promo-banner --out "$work/promo.png" --json >/dev/null
test -s "$work/promo.png"
echo "import round trip: ok"

git apply e2e/inject-bug.patch

bug_code=0
"$protodactyl_bin" compare login --target flutter --json >"$work/bug.json" || bug_code=$?
if [ "$bug_code" -ne 3 ]; then
  echo "bug compare exited $bug_code, expected 3" >&2
  cat "$work/bug.json" >&2
  exit 1
fi
node e2e/check.mjs bug "$work/bug.json"
echo "bug compare: ok"
