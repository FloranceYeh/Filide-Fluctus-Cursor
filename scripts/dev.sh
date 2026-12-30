#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

child_pid=""

stop_child() {
    if [[ -n "$child_pid" ]] && kill -0 "$child_pid" 2>/dev/null; then
        if command -v pkill >/dev/null 2>&1; then
            pkill -P "$child_pid" 2>/dev/null || true
        fi
        kill "$child_pid" 2>/dev/null || true
        wait "$child_pid" 2>/dev/null || true
    fi
    child_pid=""
}

cleanup() {
    stop_child
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

source_snapshot() {
    {
        if [[ "$(uname -s)" == "Darwin" ]]; then
            find crates assets -type f -exec stat -f '%m %z %N' {} +
        else
            find crates assets -type f -exec stat -c '%Y %s %n' {} +
        fi
        printf '%s\n' Cargo.toml Cargo.lock
    } | LC_ALL=C sort
}

start_app() {
    FFC_DEBUG_MODE=1 ./target/debug/filide-fluctus-cursor --debug "$@" &
    child_pid=$!
}

echo "Building Filide Fluctus Cursor..."
if ! cargo build -p filide-fluctus-cursor; then
    echo "Initial build failed." >&2
    exit 1
fi

start_app "$@"
baseline="$(source_snapshot)"
echo "Watching crates/, assets/, Cargo.toml and Cargo.lock."

while true; do
    sleep 0.25
    current="$(source_snapshot)"
    [[ "$current" == "$baseline" ]] && continue

    while true; do
        sleep 0.8
        settled="$(source_snapshot)"
        if [[ "$settled" == "$current" ]]; then
            break
        fi
        current="$settled"
    done

    echo "Source changed. Building..."
    if cargo build -p filide-fluctus-cursor; then
        after_build="$(source_snapshot)"
        if [[ "$after_build" != "$current" ]]; then
            baseline="$current"
            echo "More changes arrived during the build. Building again before restart."
            continue
        fi
        stop_child
        start_app "$@"
        baseline="$after_build"
        echo "Debug app restarted."
    else
        echo "Build failed. Keeping the previous app running." >&2
        baseline="$(source_snapshot)"
    fi
done
