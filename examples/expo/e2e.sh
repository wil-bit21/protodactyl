#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_adapter="$(cd "$here/../../adapters/react-native" && pwd)"
protodactyl_bin="${PROTODACTYL_BIN:-protodactyl}"
port="${PROTODACTYL_E2E_PORT:-8081}"
url="http://127.0.0.1:${port}"
export EXPO_NO_TELEMETRY=1
export EXPO_PUBLIC_PROTODACTYL=1
export CI=1

work="$(mktemp -d)"
serve_pid=""

stop_server() {
  if [ -n "$serve_pid" ]; then
    kill -TERM -- "-$serve_pid" 2>/dev/null || true
    if command -v pkill >/dev/null 2>&1; then
      pkill -TERM -P "$serve_pid" 2>/dev/null || true
    else
      echo "warning: pkill not found, child-kill fallback skipped" >&2
    fi
    kill -TERM "$serve_pid" 2>/dev/null || true
    sleep 1
    kill -KILL -- "-$serve_pid" 2>/dev/null || true
    if command -v pkill >/dev/null 2>&1; then
      pkill -KILL -P "$serve_pid" 2>/dev/null || true
    fi
    kill -KILL "$serve_pid" 2>/dev/null || true
    wait "$serve_pid" 2>/dev/null || true
    serve_pid=""
  fi
}

cleanup() {
  stop_server
  rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

copy_tree() {
  mkdir -p "$2"
  (cd "$1" && tar --exclude=node_modules --exclude=dist --exclude=.expo --exclude=.protodactyl -cf - .) | (cd "$2" && tar -xf -)
}

start_server() {
  if command -v setsid >/dev/null 2>&1; then
    (cd "$app" && exec setsid npx --no-install serve -s -l "$port" dist >"$work/serve.log" 2>&1) &
  else
    (cd "$app" && exec npx --no-install serve -s -l "$port" dist >"$work/serve.log" 2>&1) &
  fi
  serve_pid=$!
  for _ in $(seq 1 60); do
    if curl -fs -o /dev/null "$url/home"; then
      return 0
    fi
    sleep 1
  done
  cat "$work/serve.log" >&2
  echo "serve did not start on port $port" >&2
  return 1
}

app="$work/examples/expo"
copy_tree "$here" "$app"
copy_tree "$repo_adapter" "$work/adapters/react-native"

(cd "$work/adapters/react-native" && npm ci --no-audit --no-fund && npm run build)
cd "$app"
npm ci --no-audit --no-fund

npx expo export --platform web
start_server

clean_code=0
"$protodactyl_bin" compare --all --target rn --url "$url" --json >"$work/clean.json" || clean_code=$?
if [ "$clean_code" -ne 0 ]; then
  echo "clean compare exited $clean_code, expected 0" >&2
  cat "$work/clean.json" >&2
  exit 1
fi
node e2e/check.mjs clean "$work/clean.json"
echo "clean compare: ok"

stop_server
(cd "$app" && git apply e2e/inject-bug.patch)
npx expo export --platform web
start_server

bug_code=0
"$protodactyl_bin" compare login --target rn --url "$url" --json >"$work/bug.json" || bug_code=$?
if [ "$bug_code" -ne 3 ]; then
  echo "bug compare exited $bug_code, expected 3" >&2
  cat "$work/bug.json" >&2
  exit 1
fi
node e2e/check.mjs bug "$work/bug.json"
echo "bug compare: ok"
