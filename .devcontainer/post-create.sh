#!/usr/bin/env bash
# Post-create script for the Gen devcontainer.
# Installs system packages, Rust toolchain, RISC-V target, and gen CLI.
# Runs as the 'vscode' user (has sudo). gh auth is persisted via named volume.
set -euo pipefail

RUST_VERSION="1.93.1"
RISCV_TARGET="riscv32im-unknown-none-elf"
GEN_FRAMEWORK_REPO="gen-bc/gen-framework-preview"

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

# --- Rust toolchain ---
if ! command -v rustup &>/dev/null; then
    echo "Installing Rust ${RUST_VERSION}..."
    curl -sSfL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}"
    source "${HOME}/.cargo/env"
else
    echo "Rust already installed: $(rustc --version 2>/dev/null || echo 'rustup present, no default toolchain')"
fi

# --- RISC-V target ---
if ! rustup target list --installed | grep -q "${RISCV_TARGET}"; then
    echo "Adding RISC-V target..."
    rustup target add "${RISCV_TARGET}"
else
    echo "RISC-V target already installed"
fi

# --- rustfmt + clippy ---
rustup component add rustfmt clippy 2>/dev/null || true

# --- Gen CLI ---
# Check: already in PATH > local binary in .devcontainer/ > download from releases
if command -v gen &>/dev/null; then
    echo "gen CLI already installed: $(command -v gen)"
elif [ -f ".devcontainer/gen" ]; then
    echo "Found local gen binary in .devcontainer/"
    cp .devcontainer/gen "${HOME}/bin/gen"
    chmod +x "${HOME}/bin/gen"
    echo "gen CLI installed at ${HOME}/bin/gen"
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
        echo "Rust and RISC-V toolchain are installed. Only gen CLI is missing."
        exit 0
    fi

    ARCH=$(uname -m)
    case "$ARCH" in
        aarch64) ASSET="gen-linux-arm64" ;;
        x86_64)  ASSET="gen-linux-x86_64" ;;
        *)       echo "Unsupported arch: $ARCH" && exit 1 ;;
    esac

    echo "Downloading gen CLI (${ASSET}) from ${GEN_FRAMEWORK_REPO} releases..."
    gh release download --repo "${GEN_FRAMEWORK_REPO}" --dir "${HOME}/bin" --pattern "${ASSET}" --clobber
    mv "${HOME}/bin/${ASSET}" "${HOME}/bin/gen"
    chmod +x "${HOME}/bin/gen"
    echo "gen CLI installed at ${HOME}/bin/gen"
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
    git config --global credential.https://github.com.helper ""
    git config --global --add credential.https://github.com.helper "!gh auth git-credential"
fi

# --- Ensure PATH includes cargo/bin and ~/bin in future shells ---
PATHS_LINE='export PATH="${HOME}/.cargo/bin:${HOME}/bin:${PATH}"'
grep -qF 'cargo/bin' "${HOME}/.bashrc" 2>/dev/null || echo "${PATHS_LINE}" >> "${HOME}/.bashrc"

echo ""
echo "=== Setup complete ==="
echo "Rust: $(rustc --version 2>/dev/null || echo 'not installed')"
echo "gen CLI: $(gen --help 2>/dev/null | head -1 || echo 'not available')"
