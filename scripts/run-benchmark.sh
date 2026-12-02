#!/usr/bin/env bash
# Runs Ecliven Code in unattended benchmark mode against a workspace and task prompt,
# exporting the structured JSON trajectory and printing the git diff produced.
#
# Usage:
#   ./scripts/run-benchmark.sh <workspace_dir> <prompt_file_or_text> <trajectory_out.json>
#
# Environment overrides:
#   ECLIVEN_BIN        Path to ecliven binary (default: ecliven)
#   ECLIVEN_PROVIDER   Provider name (optional)
#   ECLIVEN_MODEL      Model override (optional)
#   ECLIVEN_MAX_ITER   Max tool iterations (default: 40)
#   ECLIVEN_SANDBOX    Sandbox mode (default: workspace-write)

set -euo pipefail

if [ "$#" -lt 3 ]; then
  echo "Usage: $0 <workspace_dir> <prompt_file_or_text> <trajectory_out.json>" >&2
  exit 2
fi

WORKSPACE="$1"
PROMPT_ARG="$2"
TRAJ_OUT="$3"

BIN="${ECLIVEN_BIN:-ecliven}"
MAX_ITER="${ECLIVEN_MAX_ITER:-40}"
SANDBOX="${ECLIVEN_SANDBOX:-workspace-write}"

if [ -f "$PROMPT_ARG" ]; then
  PROMPT="$(cat "$PROMPT_ARG")"
else
  PROMPT="$PROMPT_ARG"
fi

ARGS=(
  --dir "$WORKSPACE"
  --non-interactive
  --sandbox "$SANDBOX"
  --max-iterations "$MAX_ITER"
  --trajectory "$TRAJ_OUT"
  --prompt "$PROMPT"
)

if [ -n "${ECLIVEN_PROVIDER:-}" ]; then
  ARGS+=(--provider "$ECLIVEN_PROVIDER")
fi
if [ -n "${ECLIVEN_MODEL:-}" ]; then
  ARGS+=(--model "$ECLIVEN_MODEL")
fi

"$BIN" "${ARGS[@]}"
