#!/bin/bash

set -euo pipefail

SCRIPT_PATH="${BASH_SOURCE[0]}"
if [[ "${SCRIPT_PATH}" != */* ]]; then
    SCRIPT_PATH="$(type -P -- "${SCRIPT_PATH}")"
fi
SCRIPT_DIR="$(cd -- "${SCRIPT_PATH%/*}" && pwd -P)"
SCRIPT_PATH="${SCRIPT_DIR}/cargo-with-local-validator.sh"

resolve_cargo_binary_path() {
    local configured_path=""
    if [[ -n "${GEN_REAL_CARGO_PATH:-}" ]]; then
        configured_path="${GEN_REAL_CARGO_PATH}"
    elif [[ -n "${HOME:-}" ]]; then
        configured_path="${HOME}/.cargo/bin/cargo"
    fi

    if [[ -n "${configured_path}" && -x "${configured_path}" && "${configured_path}" != "${SCRIPT_PATH}" ]]; then
        printf '%s\n' "${configured_path}"
        return 0
    fi

    local path_entry
    local -a path_entries=()
    IFS=':' read -r -a path_entries <<< "${PATH:-}"
    for path_entry in "${path_entries[@]}"; do
        [[ -n "${path_entry}" ]] || continue
        local candidate="${path_entry}/cargo"
        if [[ -x "${candidate}" && "${candidate}" != "${SCRIPT_PATH}" ]]; then
            printf '%s\n' "${candidate}"
            return 0
        fi
    done

    echo "Unable to resolve the real cargo binary" >&2
    exit 1
}

should_ensure_validator() {
    local -a args=("$@")
    local subcommand_idx=0

    if [[ "${args[0]:-}" == +* ]]; then
        subcommand_idx=1
    fi

    case "${args[$subcommand_idx]:-}" in
        test | nextest)
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

if should_ensure_validator "$@"; then
    export GEN_VALIDATOR_MODE="${GEN_VALIDATOR_MODE:-external}"
    export VALIDATOR_RPC_URL="${VALIDATOR_RPC_URL:-http://127.0.0.1:30001}"

    /bin/bash "${SCRIPT_DIR}/ensure-local-validator.sh"
fi

REAL_CARGO_PATH="$(resolve_cargo_binary_path)"
exec "${REAL_CARGO_PATH}" "$@"
