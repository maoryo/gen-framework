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
DOCKER_IMAGE_NAME="gen-cli"
DOCKER_IMAGE_TAG="latest"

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
    --version VERSION      Install a specific version (e.g. 0.1.0). Falls back to .gen-framework-version in cwd.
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
    gh release download -R ${REPO_ORG}/${REPO_NAME} -p "install.sh" && bash install.sh

    # Install a specific version
    gh release download -R ${REPO_ORG}/${REPO_NAME} -p "install.sh" && bash install.sh --version 0.1.0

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

# If no explicit --version, try .gen-framework-version in cwd.
if [[ -z "${VERSION}" ]] && [[ -f ".gen-framework-version" ]]; then
    VERSION="$(tr -d '\r\n' < ".gen-framework-version")"
    info "Using version from .gen-framework-version: ${VERSION}"
fi

if [[ -z "${VERSION}" ]]; then
    error "No version specified. Provide --version or run from a directory containing .gen-framework-version."
    usage
    exit 1
fi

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

detect_docker_platform_asset() {
    local docker_platform
    docker_platform="$(
        docker version --format '{{.Server.Os}}/{{.Server.Arch}}' 2>/dev/null || true
    )"

    case "${docker_platform}" in
        linux/amd64)
            echo "gen-linux-x86_64"
            ;;
        linux/arm64|linux/aarch64)
            echo "gen-linux-arm64"
            ;;
        "")
            warn "Docker is installed but the daemon is unavailable; skipping gen-cli Docker image build"
            return 1
            ;;
        *)
            warn "Unsupported Docker platform '${docker_platform}'; skipping gen-cli Docker image build"
            return 1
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

    download_asset "${ASSET_NAME}" "${TARGET}"
    verify_checksum "${ASSET_NAME}" "${TARGET}" || exit 1
    chmod +x "${TARGET}"
    success "Installed gen to ${TARGET}"
}

download_asset() {
    local asset_name="$1"
    local target_path="$2"

    info "Downloading ${asset_name} (${TAG})..."
    gh release download "${TAG}" \
        --repo "${REPO}" \
        --pattern "${asset_name}" \
        --output "${target_path}" \
        --clobber
}

verify_checksum() {
    local asset_name="$1"
    local target_path="$2"
    info "Verifying checksum..."
    local checksum_file
    checksum_file="$(mktemp)"
    if gh release download "${TAG}" \
        --repo "${REPO}" \
        --pattern "checksums-sha256.txt" \
        --output "${checksum_file}" \
        --clobber 2>/dev/null; then
        local expected
        expected="$(awk -v asset="${asset_name}" '$2 == asset { print $1; exit }' "${checksum_file}")"
        if [ -z "${expected}" ]; then
            warn "No checksum entry for ${asset_name} in checksums file — skipping verification"
        else
            local actual
            if command -v sha256sum &>/dev/null; then
                actual="$(sha256sum "${target_path}" | awk '{print $1}')"
            else
                actual="$(shasum -a 256 "${target_path}" | awk '{print $1}')"
            fi
            if [ "${actual}" != "${expected}" ]; then
                error "Checksum verification FAILED"
                error "  Expected: ${expected}"
                error "  Actual:   ${actual}"
                rm -f "${target_path}"
                return 1
            fi
            success "Checksum verified"
        fi
        rm -f "${checksum_file}"
    else
        warn "No checksums file found in release — skipping verification"
        rm -f "${checksum_file}"
    fi
}

build_docker_image() {
    if ! command -v docker &>/dev/null; then
        info "Docker not installed; skipping gen-cli Docker image build"
        return
    fi

    local docker_asset
    docker_asset="$(detect_docker_platform_asset)" || return

    local docker_build_dir
    docker_build_dir="$(mktemp -d)"
    trap 'rm -rf "${docker_build_dir}"' RETURN

    local docker_binary_path="${docker_build_dir}/gen"
    local dockerfile_path="${docker_build_dir}/Dockerfile"
    local docker_image_ref="${DOCKER_IMAGE_NAME}:${DOCKER_IMAGE_TAG}"

    info "Preparing Docker image asset: ${docker_asset}"
    if ! download_asset "${docker_asset}" "${docker_binary_path}"; then
        warn "Failed to download ${docker_asset}; skipping gen-cli Docker image build"
        return
    fi
    if ! verify_checksum "${docker_asset}" "${docker_binary_path}"; then
        warn "Checksum verification failed for ${docker_asset}; skipping gen-cli Docker image build"
        return
    fi
    chmod +x "${docker_binary_path}"

    cat > "${dockerfile_path}" <<'EOF'
FROM ubuntu:24.04
COPY gen /usr/local/bin/gen
CMD ["gen"]
EOF

    info "Building Docker image ${docker_image_ref}"
    if docker build --tag "${docker_image_ref}" "${docker_build_dir}"; then
        success "Built Docker image ${docker_image_ref}"
    else
        warn "Failed to build Docker image ${docker_image_ref}; continuing without local Docker image"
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
build_docker_image
ensure_on_path
setup_env

