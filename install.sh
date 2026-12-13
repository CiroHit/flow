#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PI_AGENT_DIR="${HOME}/.pi/agent"
PI_BIN_DIR="${PI_AGENT_DIR}/bin"
PI_PROMPTS_DIR="${PI_AGENT_DIR}/prompts"
LOCAL_BIN_DIR="${HOME}/.local/bin"

mkdir -p "$PI_BIN_DIR" "$PI_PROMPTS_DIR" "$LOCAL_BIN_DIR"

ln -sf "${REPO_DIR}/bin/pi-flow" "${PI_BIN_DIR}/pi-flow"
ln -sf "${REPO_DIR}/bin/pi-loop" "${PI_BIN_DIR}/pi-loop"
ln -sf "${REPO_DIR}/bin/plan-to-picot.mjs" "${PI_BIN_DIR}/plan-to-picot.mjs"
ln -sf "${PI_BIN_DIR}/pi-flow" "${LOCAL_BIN_DIR}/pi-flow"
ln -sf "${PI_BIN_DIR}/pi-loop" "${LOCAL_BIN_DIR}/pi-loop"

for prompt in plan.md step.md handoff.md complete.md; do
  ln -sf "${REPO_DIR}/prompts/${prompt}" "${PI_PROMPTS_DIR}/${prompt}"
done

echo "Installed pi-flow -> ${LOCAL_BIN_DIR}/pi-flow"
echo "Installed prompts -> ${PI_PROMPTS_DIR}/{plan,step,handoff,complete}.md"
