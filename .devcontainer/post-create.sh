#!/usr/bin/env bash
# Post-create script for the Gen devcontainer.
# Installs system packages, then delegates to install.sh for gen CLI + toolchain,
# and adds devcontainer-specific extras (completions, git credentials).
# Runs as the 'vscode' user (has sudo). gh auth is persisted via named volume.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

echo "=== Setting up Gen smart contract development environment ==="

# --- Fix ownership of named volumes (root-owned on first mount) ---
sudo chown -R "$(id -u):$(id -g)" "${HOME}/.cargo" "${HOME}/.rustup" "${HOME}/.config/gh" "${HOME}/bin" 2>/dev/null || true
mkdir -p "${HOME}/.cargo" "${HOME}/.rustup" "${HOME}/.config/gh" "${HOME}/bin"

# --- System packages ---
if ! command -v riscv64-unknown-elf-ld &>/dev/null; then
    echo "Installing system packages..."
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends \
        pkg-config build-essential \
        gcc-riscv64-unknown-elf libssl-dev gh
    sudo rm -rf /var/lib/apt/lists/*
else
    echo "System packages already installed"
fi

# --- Gen CLI + Rust + RISC-V toolchain ---
# Check: already in PATH > local binary in .devcontainer/ > install.sh from releases
if command -v gen &>/dev/null; then
    echo "gen CLI already installed: $(command -v gen)"
    # Ensure RISC-V toolchain is set up
    gen genie install-env --install
elif [ -f "${SCRIPT_DIR}/gen" ]; then
    echo "Found local gen binary in .devcontainer/"
    cp "${SCRIPT_DIR}/gen" "${HOME}/bin/gen"
    chmod +x "${HOME}/bin/gen"
    echo "gen CLI installed at ${HOME}/bin/gen"
    # Install RISC-V toolchain
    "${HOME}/bin/gen" genie install-env --install
else
    # Download requires GitHub authentication
    if ! gh auth status &>/dev/null; then
        echo ""
        echo "============================================================"
        echo "  GitHub authentication required to download gen CLI"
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

    bash "${REPO_ROOT}/install.sh" --install-dir "${HOME}/bin" --non-interactive
fi

# Ensure newly installed binaries are visible to the rest of this script.
# install.sh and install-env run in child shells, so their PATH exports
# don't propagate back here.
export PATH="${HOME}/.cargo/bin:${HOME}/bin:${PATH}"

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

# --- Ensure PATH includes cargo/bin and ~/bin in future shells ---
PATHS_LINE='export PATH="${HOME}/.cargo/bin:${HOME}/bin:${PATH}"'
grep -qF 'cargo/bin' "${HOME}/.bashrc" 2>/dev/null || echo "${PATHS_LINE}" >> "${HOME}/.bashrc"

echo ""
echo "=== Setup complete ==="
echo "Rust: $(rustc --version 2>/dev/null || echo 'not installed')"
echo "gen CLI: $(gen --help 2>/dev/null | head -1 || echo 'not available')"
