#!/usr/bin/env bash
# Gen Framework installer
# Downloads the gen CLI binary and sets up the development environment.
#
# Usage:
#   gh release download -R REPO -p "install.sh" && bash install.sh
#   gh release download -R REPO -p "install.sh" && bash install.sh --version 0.1.0
# where REPO defaults to gen-bc/gen-framework-preview

set -euo pipefail

# ---------------------------------------------------------------------------
# Defaults
# ---------------------------------------------------------------------------
VERSION=""
INSTALL_DIR="${HOME}/.local/bin"
REPO_ORG="gen-bc"
REPO_NAME="gen-framework-preview"
NON_INTERACTIVE=false

# ---------------------------------------------------------------------------
# Colors & helpers
# ---------------------------------------------------------------------------
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
BLUE='\033[0;34m'
BOLD='\033[1m'
NC='\033[0m' # No Color

info()    { printf "${BLUE}ℹ${NC}  %s\n" "$*"; }
success() { printf "${GREEN}✔${NC}  %s\n" "$*"; }
warn()    { printf "${YELLOW}⚠${NC}  %s\n" "$*"; }
error()   { printf "${RED}✖${NC}  %s\n" "$*" >&2; }

# ---------------------------------------------------------------------------
# Usage
# ---------------------------------------------------------------------------
usage() {
    cat <<EOF
${BOLD}Gen Framework Installer${NC}

Downloads the gen CLI binary for your platform and sets up the RISC-V
development environment.

${BOLD}USAGE${NC}
    install.sh [OPTIONS]

${BOLD}OPTIONS${NC}
    --version VERSION      Install a specific version (e.g. 0.1.0). Default: latest release.
    --install-dir PATH     Directory to install the gen binary. Default: ~/.local/bin
    --repo ORG/REPO        GitHub repo to download from. Default: gen-bc/gen-framework-preview
    --non-interactive      Skip prompts (auto-accept PATH modification).
    --help                 Show this help message.

${BOLD}PREREQUISITES${NC}
    - GitHub CLI (gh) installed and authenticated:
        brew install gh   # or see https://cli.github.com
        gh auth login

${BOLD}EXAMPLES${NC}
    # Install latest version
    gh release download -R ${REPO} -p "install.sh" && bash install.sh

    # Install a specific version
    gh release download -R ${REPO} -p "install.sh" && bash install.sh --version 0.1.0

    # Install to a custom directory
    bash install.sh --install-dir ~/bin
EOF
}

# ---------------------------------------------------------------------------
# Parse arguments
# ---------------------------------------------------------------------------
while [[ $# -gt 0 ]]; do
    case "$1" in
        --version)
            if [[ $# -lt 2 || "${2:-}" == --* ]]; then
                error "--version requires a value"
                usage
                exit 1
            fi
            VERSION="${2#v}"
            shift 2
            ;;
        --install-dir)
            if [[ $# -lt 2 || "${2:-}" == --* ]]; then
                error "--install-dir requires a path"
                usage
                exit 1
            fi
            INSTALL_DIR="$2"
            shift 2
            ;;
        --repo)
            if [[ $# -lt 2 || "${2:-}" == --* ]]; then
                error "--repo requires a value (e.g. org/repo)"
                usage
                exit 1
            fi
            REPO_ORG="${2%%/*}"
            REPO_NAME="${2#*/}"
            shift 2
            ;;
        --non-interactive)
            NON_INTERACTIVE=true
            shift
            ;;
        --help)
            usage
            exit 0
            ;;
        *)
            error "Unknown option: $1"
            usage
            exit 1
            ;;
    esac
done

REPO="${REPO_ORG}/${REPO_NAME}"

# ---------------------------------------------------------------------------
# Step 1: Detect OS + architecture
# ---------------------------------------------------------------------------
detect_platform() {
    local os arch
    os="$(uname -s)"
    arch="$(uname -m)"

    case "${os}" in
        Darwin)
            case "${arch}" in
                arm64) echo "gen-darwin-arm64" ;;
                *)
                    error "Unsupported macOS architecture: ${arch}"
                    error "Only Apple Silicon (arm64) is supported."
                    exit 1
                    ;;
            esac
            ;;
        Linux)
            case "${arch}" in
                x86_64)  echo "gen-linux-x86_64" ;;
                aarch64) echo "gen-linux-arm64" ;;
                *)
                    error "Unsupported Linux architecture: ${arch}"
                    error "Supported: x86_64, aarch64"
                    exit 1
                    ;;
            esac
            ;;
        *)
            error "Unsupported operating system: ${os}"
            error "Supported: macOS (Darwin), Linux"
            exit 1
            ;;
    esac
}

setup_env() {
    echo ""
    info "Setting up development environment (Rust + RISC-V toolchain)..."
    "${TARGET}" genie install-env --install
}

# ---------------------------------------------------------------------------
# Step 2: Verify gh CLI is available and authenticated
# ---------------------------------------------------------------------------
check_gh_auth() {
    if ! command -v gh &>/dev/null; then
        error "GitHub CLI (gh) is required but not installed."
        echo ""
        echo "  Install instructions: https://cli.github.com"
        echo ""
        echo "  Then authenticate:"
        echo "    gh auth login"
        exit 1
    fi

    if ! gh auth status &>/dev/null; then
        error "GitHub CLI is not authenticated."
        echo ""
        echo "  Run:"
        echo "    gh auth login"
        echo ""
        echo "  The ${REPO_NAME} repo is private and requires authentication."
        exit 1
    fi

    success "GitHub CLI authenticated"
}

# ---------------------------------------------------------------------------
# Step 3: Resolve version
# ---------------------------------------------------------------------------
resolve_version() {
    if [[ -z "${VERSION}" ]]; then
        info "Resolving latest release version..."
        VERSION="$(gh release view --repo "${REPO}" --json tagName --jq '.tagName' | sed 's/^v//')"
        if [[ -z "${VERSION}" ]]; then
            error "Could not determine latest release version."
            exit 1
        fi
    fi

    TAG="v${VERSION}"
    success "Version: ${VERSION} (${TAG})"
}

# ---------------------------------------------------------------------------
# Step 4: Download gen binary
# ---------------------------------------------------------------------------
download_binary() {
    TARGET="${INSTALL_DIR}/gen"
    info "Creating install directory: ${INSTALL_DIR}"
    mkdir -p "${INSTALL_DIR}"

    info "Downloading ${ASSET_NAME} (${TAG})..."
    gh release download "${TAG}" \
        --repo "${REPO}" \
        --pattern "${ASSET_NAME}" \
        --output "${TARGET}" \
        --clobber

    verify_checksum
    chmod +x "${TARGET}"
    success "Installed gen to ${TARGET}"
}

verify_checksum() {
    info "Verifying checksum..."
    local checksum_file
    checksum_file="$(mktemp)"
    if gh release download "${TAG}" \
        --repo "${REPO}" \
        --pattern "checksums-sha256.txt" \
        --output "${checksum_file}" \
        --clobber 2>/dev/null; then
        local expected
        expected="$(grep -F "${ASSET_NAME}" "${checksum_file}" | awk '{print $1}')"
        if [ -z "${expected}" ]; then
            warn "No checksum entry for ${ASSET_NAME} in checksums file — skipping verification"
        else
            local actual
            if command -v sha256sum &>/dev/null; then
                actual="$(sha256sum "${TARGET}" | awk '{print $1}')"
            else
                actual="$(shasum -a 256 "${TARGET}" | awk '{print $1}')"
            fi
            if [ "${actual}" != "${expected}" ]; then
                error "Checksum verification FAILED"
                error "  Expected: ${expected}"
                error "  Actual:   ${actual}"
                rm -f "${TARGET}"
                exit 1
            fi
            success "Checksum verified"
        fi
        rm -f "${checksum_file}"
    else
        warn "No checksums file found in release — skipping verification"
        rm -f "${checksum_file}"
    fi
}

# ---------------------------------------------------------------------------
# Step 5: Ensure install dir is on PATH
# ---------------------------------------------------------------------------
ensure_on_path() {
    if echo "${PATH}" | tr ':' '\n' | grep -qx "${INSTALL_DIR}"; then
        success "${INSTALL_DIR} is already on PATH"
        return
    fi

    warn "${INSTALL_DIR} is not on your PATH."

    # Detect shell rc file
    local rc_file=""
    local shell_name
    shell_name="$(basename "${SHELL:-/bin/bash}")"
    case "${shell_name}" in
        zsh)  rc_file="${HOME}/.zshrc" ;;
        bash)
            if [[ -f "${HOME}/.bash_profile" ]]; then
                rc_file="${HOME}/.bash_profile"
            else
                rc_file="${HOME}/.bashrc"
            fi
            ;;
        *)    rc_file="${HOME}/.profile" ;;
    esac

    local export_line="export PATH=\"${INSTALL_DIR}:\$PATH\""

    # Check if already in rc file
    if [[ -f "${rc_file}" ]] && grep -qF "${INSTALL_DIR}" "${rc_file}"; then
        info "PATH entry already exists in ${rc_file} (will take effect in a new shell)"
        return
    fi

    if [[ "${NON_INTERACTIVE}" == "true" ]]; then
        answer="y"
    else
        echo ""
        printf "  Add the following to ${BOLD}%s${NC}?\n" "${rc_file}"
        printf "    %s\n\n" "${export_line}"
        printf "  [Y/n] "
        read -r answer </dev/tty || answer="y"
    fi

    if [[ "${answer}" =~ ^[Yy]?$ ]]; then
        {
            echo ""
            echo "# Added by Gen Framework installer"
            echo "${export_line}"
        } >> "${rc_file}"
        success "Added to ${rc_file}"
        info "Run 'source ${rc_file}' or open a new terminal for this to take effect."
    else
        warn "Skipped PATH modification."
        info "Add this to your shell config manually:"
        echo "    ${export_line}"
    fi

    # Export for current session so install-env works
    export PATH="${INSTALL_DIR}:${PATH}"
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
info "Detecting platform..."
ASSET_NAME="$(detect_platform)"
success "Platform: ${ASSET_NAME}"

check_gh_auth
resolve_version
download_binary
ensure_on_path
setup_env

