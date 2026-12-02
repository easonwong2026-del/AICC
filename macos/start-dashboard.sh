#!/bin/bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BRIDGE="$ROOT/dist/mac/AICC.app/Contents/Helpers/aicc-bridge"
if [[ "${AICC_DEV:-0}" == "1" ]]; then
  if [[ -n "${AICC_BRIDGE_PATH:-}" && -x "$AICC_BRIDGE_PATH" ]]; then
    BRIDGE="$AICC_BRIDGE_PATH"
  elif [[ ! -x "$BRIDGE" ]]; then
    for profile in release debug; do
      candidate="$ROOT/bridge/target/$profile/aicc-bridge"
      if [[ -x "$candidate" ]]; then
        BRIDGE="$candidate"
        break
      fi
    done
  fi
fi
if [[ ! -x "$BRIDGE" ]]; then
  echo "Build AICC.app, or build bridge/Cargo.toml and run with AICC_DEV=1." >&2
  exit 1
fi
exec "$BRIDGE" "$@"
