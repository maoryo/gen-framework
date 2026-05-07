#!/bin/bash

set -euo pipefail

VALIDATOR_RPC_URL="${VALIDATOR_RPC_URL:-http://127.0.0.1:30001}"
GEN_CLI_PATH="${GEN_CLI_PATH:-gen}"
STATE_DIR="${STATE_DIR:-.gen-test-tools}"
PID_FILE="${STATE_DIR}/local-validator.pid"
LOG_FILE="${STATE_DIR}/local-validator.log"
READY_TIMEOUT_IN_SECONDS="${READY_TIMEOUT_IN_SECONDS:-120}"
LOCK_DIR="${STATE_DIR}/local-validator.lock"
LOCK_OWNER_PID_FILE="${LOCK_DIR}/owner_pid"

mkdir -p "${STATE_DIR}"

if ! command -v curl >/dev/null 2>&1; then
    echo "curl is required to probe ${VALIDATOR_RPC_URL}" >&2
    exit 1
fi

validator_is_ready() {
    local http_code
    http_code="$(
        curl \
            --silent \
            --show-error \
            --connect-timeout 1 \
            --max-time 2 \
            --output /dev/null \
            --write-out '%{http_code}' \
            --header 'Content-Type: application/json' \
            --data '{"jsonrpc":"2.0","id":1,"method":"get_block","params":{"block_index":0}}' \
            "${VALIDATOR_RPC_URL}" 2>/dev/null || true
    )"

    [[ -n "${http_code}" && "${http_code}" != "000" ]]
}

wait_for_validator() {
    local attempt_count=0

    while (( attempt_count < READY_TIMEOUT_IN_SECONDS )); do
        if validator_is_ready; then
            return 0
        fi

        sleep 1
        attempt_count=$((attempt_count + 1))
    done

    return 1
}

running_pid_from_file() {
    if [[ ! -f "${PID_FILE}" ]]; then
        return 1
    fi

    local validator_pid
    validator_pid="$(<"${PID_FILE}")"

    if [[ -z "${validator_pid}" ]]; then
        return 1
    fi

    local validator_cmdline
    validator_cmdline="$(ps -o args= -p "${validator_pid}" 2>/dev/null || true)"
    if kill -0 "${validator_pid}" 2>/dev/null &&
        [[ "${validator_cmdline}" == *"service validator local"* ]]; then
        printf '%s\n' "${validator_pid}"
        return 0
    fi

    rm -f "${PID_FILE}"
    return 1
}

start_validator() {
    local -a validator_cmd=("${GEN_CLI_PATH}" service validator local)
    if [[ -n "${GEN_VALIDATOR_CONFIG:-}" ]]; then
        validator_cmd+=(--config "${GEN_VALIDATOR_CONFIG}")
    else
        validator_cmd+=(--embedded-config)
    fi

    if [[ ! -x "${GEN_CLI_PATH}" ]] && ! command -v "${GEN_CLI_PATH}" >/dev/null 2>&1; then
        echo "gen CLI not found: ${GEN_CLI_PATH}" >&2
        exit 1
    fi

    echo "Starting local validator with ${GEN_CLI_PATH} service validator local"
    : > "${LOG_FILE}"
    nohup "${validator_cmd[@]}" </dev/null >>"${LOG_FILE}" 2>&1 &
    local validator_pid=$!
    disown "${validator_pid}" 2>/dev/null || true
    printf '%s\n' "${validator_pid}" > "${PID_FILE}"
}

acquire_start_lock() {
    local attempt_count=0
    while ! mkdir "${LOCK_DIR}" 2>/dev/null; do
        echo "Another instance is starting the validator; waiting for readiness"
        if validator_is_ready; then
            echo "Validator is ready at ${VALIDATOR_RPC_URL}"
            exit 0
        fi
        if is_lock_stale; then
            echo "Removing stale validator startup lock ${LOCK_DIR}"
            rm -rf "${LOCK_DIR}"
            continue
        fi
        if (( attempt_count >= READY_TIMEOUT_IN_SECONDS )); then
            echo "Timed out waiting for validator startup lock ${LOCK_DIR}" >&2
            exit 1
        fi
        sleep 1
        attempt_count=$((attempt_count + 1))
    done

    printf '%s\n' "$$" > "${LOCK_OWNER_PID_FILE}"
    trap 'rm -rf "${LOCK_DIR}"' EXIT
}

is_lock_stale() {
    if [[ ! -d "${LOCK_DIR}" ]]; then
        return 1
    fi

    if [[ ! -f "${LOCK_OWNER_PID_FILE}" ]]; then
        return 0
    fi

    local owner_pid
    owner_pid="$(<"${LOCK_OWNER_PID_FILE}")"
    if [[ -z "${owner_pid}" ]]; then
        return 0
    fi

    if kill -0 "${owner_pid}" 2>/dev/null; then
        return 1
    fi

    return 0
}

if validator_is_ready; then
    echo "Validator already reachable at ${VALIDATOR_RPC_URL}; reusing existing process"
    exit 0
fi

acquire_start_lock

if validator_is_ready; then
    echo "Validator already reachable at ${VALIDATOR_RPC_URL}; reusing existing process"
    exit 0
fi

if running_pid="$(running_pid_from_file)"; then
    echo "Validator process ${running_pid} is already starting; waiting for readiness"
else
    start_validator
fi

if wait_for_validator; then
    echo "Validator is ready at ${VALIDATOR_RPC_URL}"
    exit 0
fi

echo "Validator did not become ready within ${READY_TIMEOUT_IN_SECONDS}s" >&2
if [[ -f "${LOG_FILE}" ]]; then
    echo "--- ${LOG_FILE} ---" >&2
    tail -n 200 "${LOG_FILE}" >&2
fi
exit 1
