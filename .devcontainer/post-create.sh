#!/usr/bin/env bash
# Post-create script for the Gen devcontainer.
# Installs system packages, then delegates to install.sh for gen CLI + toolchain,
# and adds devcontainer-specific extras (completions, git credentials).
# Runs as the 'vscode' user (has sudo). gh auth is persisted via named volume.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
# Keep devcontainer builds out of the workspace-root `target/` directory.
# In local devcontainers, mounting directly onto `${WORKSPACE_ROOT}/target` can
# leave behind a host-owned directory that later breaks `gen genie init-contract
# --extract-here` when Cargo tries to write contract artifacts there.
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${WORKSPACE_ROOT}/devcontainer_target}"

echo "=== Setting up Gen smart contract development environment ==="

has_github_auth() {
    [[ -n "${GH_TOKEN:-}" ]] || gh auth status &>/dev/null
}

persist_gh_auth_from_token() {
    if [[ -z "${GH_TOKEN:-}" ]]; then
        return 0
    fi

    if env -u GH_TOKEN gh auth status &>/dev/null; then
        return 0
    fi

    echo "Persisting GH_TOKEN for GitHub CLI operations..."
    printf '%s\n' "${GH_TOKEN}" | env -u GH_TOKEN gh auth login --hostname github.com --with-token >/dev/null
}

configure_github_git_credentials() {
    # Codespaces injects a generic credential.helper in /etc/gitconfig.
    # It returns a repo-scoped token that can shadow GH_TOKEN and break Cargo's
    # git fetches for private dependency repos under different owners.
    git config --global credential.helper ""
    git config --global --unset-all credential.https://github.com.helper 2>/dev/null || true

    if [[ -n "${GH_TOKEN:-}" ]]; then
        # Cargo fetches git dependencies through `git` when `git-fetch-with-cli = true`.
        # Give git an HTTPS credential source backed directly by GH_TOKEN so
        # rust-analyzer/cargo metadata can fetch private repos in Codespaces.
        git config --global --add credential.https://github.com.helper \
            '!f() { if [ "$1" = get ] && [ -n "${GH_TOKEN:-}" ]; then echo username=x-access-token; echo "password=${GH_TOKEN}"; fi; }; f'
    fi

    if gh auth status &>/dev/null; then
        git config --global --add credential.https://github.com.helper "!gh auth git-credential"
    fi
}

resolve_real_gen_from_path() {
    local wrapper_path="${WORKSPACE_ROOT}/.vscode/bin/gen"
    local path_entry
    local -a path_entries=()
    IFS=':' read -r -a path_entries <<< "${PATH:-}"

    for path_entry in "${path_entries[@]}"; do
        [[ -n "${path_entry}" ]] || continue
        local candidate="${path_entry}/gen"
        if [[ -x "${candidate}" && "${candidate}" != "${wrapper_path}" ]]; then
            printf '%s\n' "${candidate}"
            return 0
        fi
    done

    return 1
}

print_github_auth_failure() {
    echo ""
    echo "============================================================"
    echo "  GitHub authentication is required to finish devcontainer setup"
    echo ""
    echo "  The gen CLI could not be installed because the container cannot"
    echo "  access GitHub."
    echo ""
    if [[ -n "${CODESPACES:-}" ]]; then
        echo "  In GitHub Codespaces:"
        echo "    1. Add a Codespaces secret named GH_TOKEN, or run gh auth login"
        echo "    2. Rebuild the codespace or re-run:"
        echo "         .devcontainer/post-create.sh"
    else
        echo "  In local VS Code / Cursor:"
        echo "    1. On your host machine run:"
        echo "         export GH_TOKEN=\$(gh auth token)"
        echo "    2. Reopen the project in the devcontainer"
        echo ""
        echo "  Or inside the container run:"
        echo "         gh auth login"
        echo "         .devcontainer/post-create.sh"
    fi
    echo ""
    echo "  The container was intentionally stopped here so the missing auth"
    echo "  is visible instead of leaving the environment half-configured."
    echo "============================================================"
    echo ""
}

# --- Fix ownership of named volumes (root-owned on first mount) ---
mkdir -p "${HOME}/.cargo" "${HOME}/.rustup" "${HOME}/.config/gh" "${HOME}/bin" "${CARGO_TARGET_DIR}"
sudo chown -R "$(id -u):$(id -g)" \
    "${HOME}/.cargo" \
    "${HOME}/.rustup" \
    "${HOME}/.config/gh" \
    "${HOME}/bin" \
    "${CARGO_TARGET_DIR}" 2>/dev/null || true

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

# --- Gen CLI install ---
# Prefer pre-placed .devcontainer/gen, then an already installed real gen on PATH, then
# fall back to release install.sh when authenticated.
persist_gh_auth_from_token

if [ -f "${SCRIPT_DIR}/gen" ]; then
    echo "Found local gen binary in .devcontainer/"
    cp "${SCRIPT_DIR}/gen" "${HOME}/bin/gen"
    chmod +x "${HOME}/bin/gen"
    echo "gen CLI installed at ${HOME}/bin/gen"
    "${HOME}/bin/gen" genie install-env --install
elif REAL_GEN_PATH="$(resolve_real_gen_from_path)"; then
    echo "gen CLI already installed: ${REAL_GEN_PATH}"
    "${REAL_GEN_PATH}" genie install-env --install
else
    if ! has_github_auth; then
        print_github_auth_failure
        exit 1
    else
        echo "Downloading and running install.sh from release..."
        GEN_VERSION_FILE="${WORKSPACE_ROOT}/.gen-framework-version"
        if [ ! -f "${GEN_VERSION_FILE}" ]; then
            echo "ERROR: ${GEN_VERSION_FILE} not found."
            echo ""
            echo "This devcontainer install path expects a released devcontainer bundle"
            echo "downloaded from gen-framework-preview, which includes ${GEN_VERSION_FILE}."
            echo ""
            echo "If this repository was created with 'gen genie init-contract', install"
            echo "the gen CLI separately and use that flow instead of expecting this"
            echo "standalone devcontainer bootstrap to download a pinned release."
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

# --- rustfmt + clippy (required by rust-analyzer, not installed by install-env) ---
ensure_rust_component() {
    local component_name="$1"

    if rustup component list --installed | grep -Fxq "${component_name}"; then
        echo "${component_name} already installed"
        return 0
    fi

    echo "Installing Rust component: ${component_name}"
    rustup component add "${component_name}"
}

if ! command -v rustup &>/dev/null; then
    echo "ERROR: rustup is required but was not found after environment setup."
    exit 1
fi

ensure_rust_component rustfmt
ensure_rust_component clippy

if ! command -v rustfmt &>/dev/null; then
    echo "ERROR: rustfmt is not available on PATH after installation."
    exit 1
fi

if ! cargo clippy --version &>/dev/null; then
    echo "ERROR: cargo clippy is not available after installation."
    exit 1
fi

# --- Gen CLI bash completions ---
if command -v gen &>/dev/null; then
    COMPLETIONS_LINE='eval "$(gen --generate-shell-completions bash)"'
    if ! grep -qF 'gen --generate-shell-completions bash' "${HOME}/.bashrc" 2>/dev/null; then
        echo "${COMPLETIONS_LINE}" >> "${HOME}/.bashrc"
        echo "gen CLI bash completions added to .bashrc"
    fi
fi

# --- Git credential helper for GitHub HTTPS ---
configure_github_git_credentials

# --- Ensure PATH includes the IDE cargo wrapper, ~/bin, and cargo/bin in future shells ---
PATHS_LINE="export PATH=\"${WORKSPACE_ROOT}/.vscode/bin:\${HOME}/bin:\${HOME}/.cargo/bin:\${PATH}\""
grep -Fxq "${PATHS_LINE}" "${HOME}/.bashrc" 2>/dev/null || echo "${PATHS_LINE}" >> "${HOME}/.bashrc"

echo ""
echo "=== Setup complete ==="
echo "Rust: $(rustc --version 2>/dev/null || echo 'not installed')"
echo "gen CLI: $(gen --help 2>/dev/null | head -1 || echo 'not available')"
