#!/bin/bash

set -euo pipefail

GEN_CLI_PATH="${GEN_CLI_PATH:-gen}"

exec "${GEN_CLI_PATH}" genie build "$@"
