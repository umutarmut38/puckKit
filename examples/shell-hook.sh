#!/usr/bin/env bash
# Wraps any command and reports its live status and exit outcome to a running `puck serve` daemon.
#
# Usage:
#   ./examples/shell-hook.sh cargo test --workspace
#   PUCK_NAME=ci ./examples/shell-hook.sh make build

set -u

if [ "$#" -eq 0 ]; then
  echo "Usage: $0 <command> [args...]" >&2
  exit 2
fi

PUCK_BIN="${PUCK_BIN:-puck}"
PUCK_NAME="${PUCK_NAME:-default}"
LABEL="$*"

"$PUCK_BIN" state working "Running command" --detail "$LABEL" --tone info --name "$PUCK_NAME" 2>/dev/null || true

start_ts=$(date +%s)
"$@"
status=$?
elapsed=$(( $(date +%s) - start_ts ))

if [ "$status" -eq 0 ]; then
  "$PUCK_BIN" event celebrate "Command passed" --detail "${LABEL} (${elapsed}s)" --tone ok --hold 6 --sticky --name "$PUCK_NAME" 2>/dev/null || true
else
  "$PUCK_BIN" event error "Command failed (exit ${status})" --detail "${LABEL} (${elapsed}s)" --tone error --hold 6 --sticky --name "$PUCK_NAME" 2>/dev/null || true
fi

"$PUCK_BIN" state idle --name "$PUCK_NAME" 2>/dev/null || true
exit "$status"
