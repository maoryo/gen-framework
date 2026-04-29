#!/usr/bin/env bash
# Post-create script for the Gen devcontainer.
# Installs system packages, then delegates to install.sh for gen CLI + toolchain,
# and adds devcontainer-specific extras (completions, git credentials).
# Runs as the 'vscode' user (has sudo). gh auth is persisted via named volume.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

echo "=== Setting up Gen smart contract development environment ==="

# --- Fix ownership of named volumes (root-owned on first mount) ---
sudo chown -R "$(id -u):$(id -g)" "${HOME}/.cargo" "${HOME}/.rustup" "${HOME}/.config/gh" "${HOME}/bin" 2>/dev/null || true
mkdir -p "${HOME}/.cargo" "${HOME}/.rustup" "${HOME}/.config/gh" "${HOME}/bin"

# --- System packages ---
if ! command -v riscv64-unknown-elf-ld &>/dev/null \
    || ! command -v protoc &>/dev/null \
    || [[ ! -f /usr/include/google/protobuf/empty.proto ]]
then
    echo "Installing system packages..."
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends \
        pkg-config build-essential \
        gcc-riscv64-unknown-elf libssl-dev libpq5 gh libprotobuf-dev protobuf-compiler
    sudo rm -rf /var/lib/apt/lists/*
else
    echo "System packages already installed"
fi

# --- Gen CLI + Rust + RISC-V toolchain ---
# Prefer already available gen (PATH or pre-placed .devcontainer/gen), then
# fall back to release install.sh when authenticated.
if command -v gen &>/dev/null; then
    echo "gen CLI already installed: $(command -v gen)"
    gen genie install-env --install
elif [ -f "${SCRIPT_DIR}/gen" ]; then
    echo "Found local gen binary in .devcontainer/"
    cp "${SCRIPT_DIR}/gen" "${HOME}/bin/gen"
    chmod +x "${HOME}/bin/gen"
    echo "gen CLI installed at ${HOME}/bin/gen"
    "${HOME}/bin/gen" genie install-env --install
else
    if ! gh auth status &>/dev/null; then
        echo ""
        echo "============================================================"
        echo "  GitHub authentication required to install gen CLI"
        echo ""
        echo "  Run the following command and choose HTTPS when prompted:"
        echo ""
        echo "    gh auth login"
        echo ""
        echo "  Then re-run this script:"
        echo "    .devcontainer/post-create.sh"
        echo ""
        echo "  Your token is persisted across container rebuilds."
        echo "============================================================"
        echo ""
        echo "Skipping gen CLI install. System packages are ready."
        exit 0
    fi

    echo "Downloading and running install.sh from release..."
    GEN_VERSION_FILE="${WORKSPACE_ROOT}/.gen-framework-version"
    if [ ! -f "${GEN_VERSION_FILE}" ]; then
        echo "ERROR: ${GEN_VERSION_FILE} not found. Every release bundle must include this file."
        exit 1
    fi
    GEN_PINNED_VERSION="$(tr -d '\r\n' < "${GEN_VERSION_FILE}")"
    if [ -z "${GEN_PINNED_VERSION}" ]; then
        echo "ERROR: ${GEN_VERSION_FILE} is empty. Expected a semantic version like 1.2.3."
        exit 1
    fi
    echo "Pinned to gen-framework version: ${GEN_PINNED_VERSION}"

    TEMP_INSTALL_SCRIPT="$(mktemp)"
    gh release download "v${GEN_PINNED_VERSION}" -R gen-bc/gen-framework-preview -p "install.sh" -O "${TEMP_INSTALL_SCRIPT}" --clobber
    bash "${TEMP_INSTALL_SCRIPT}" --install-dir "${HOME}/bin" --non-interactive --version "${GEN_PINNED_VERSION}"
    rm -f "${TEMP_INSTALL_SCRIPT}"
fi

# Ensure newly installed binaries are visible to the rest of this script.
# install.sh and install-env run in child shells, so their PATH exports
# don't propagate back here.
export PATH="${WORKSPACE_ROOT}/.vscode/bin:${HOME}/bin:${HOME}/.cargo/bin:${PATH}"

# Ensure the bundled wrapper scripts are executable even if extracted without mode bits.
for script_path in \
    "${WORKSPACE_ROOT}/.vscode/bin/cargo" \
    "${WORKSPACE_ROOT}/scripts/genie-build.sh" \
    "${WORKSPACE_ROOT}/scripts/cargo-with-local-validator.sh" \
    "${WORKSPACE_ROOT}/scripts/ensure-local-validator.sh" \
    "${WORKSPACE_ROOT}/scripts/test-with-local-validator.sh"
do
    [[ -e "${script_path}" ]] || continue
    [[ -x "${script_path}" ]] || chmod +x "${script_path}"
done

# --- rustfmt + clippy (not installed by install-env) ---
if command -v rustup &>/dev/null; then
    rustup component add rustfmt clippy 2>/dev/null || true
fi

# --- Gen CLI bash completions ---
if command -v gen &>/dev/null; then
    COMPLETIONS_LINE='eval "$(gen completions bash)"'
    if ! grep -qF 'gen completions bash' "${HOME}/.bashrc" 2>/dev/null; then
        echo "${COMPLETIONS_LINE}" >> "${HOME}/.bashrc"
        echo "gen CLI bash completions added to .bashrc"
    fi
fi

# --- Git credential helper for GitHub HTTPS ---
if gh auth status &>/dev/null; then
    # Clear any existing values first to avoid "cannot overwrite multiple values" on re-runs
    git config --global --unset-all credential.https://github.com.helper 2>/dev/null || true
    git config --global credential.https://github.com.helper "!gh auth git-credential"
fi

# --- Ensure PATH includes the IDE cargo wrapper, ~/bin, and cargo/bin in future shells ---
PATHS_LINE="export PATH=\"${WORKSPACE_ROOT}/.vscode/bin:\${HOME}/bin:\${HOME}/.cargo/bin:\${PATH}\""
grep -Fxq "${PATHS_LINE}" "${HOME}/.bashrc" 2>/dev/null || echo "${PATHS_LINE}" >> "${HOME}/.bashrc"

echo ""
echo "=== Setup complete ==="
echo "Rust: $(rustc --version 2>/dev/null || echo 'not installed')"
echo "gen CLI: $(gen --help 2>/dev/null | head -1 || echo 'not available')"
