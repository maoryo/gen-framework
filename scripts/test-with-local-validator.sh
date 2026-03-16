#!/bin/bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

export GEN_VALIDATOR_MODE="${GEN_VALIDATOR_MODE:-external}"
export VALIDATOR_RPC_URL="${VALIDATOR_RPC_URL:-http://127.0.0.1:30001}"

exec /bin/bash "${SCRIPT_DIR}/cargo-with-local-validator.sh" test "$@"
