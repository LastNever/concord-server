#!/usr/bin/env bash
set -euo pipefail

# ==============================================================================
# Concord Server — One-Click Linux Native Installer (systemd, Zero-Docker)
# Optimized for 512MB low-RAM VPSes (Debian / Ubuntu / Alpine / Rocky / Alma)
# ==============================================================================

REPO="LastNever/concord-server"
VERSION="${CONCORD_SERVER_VERSION:-latest}"
WEB_PORT="${CONCORD_SERVER_PORT:-}"
BIND_HOST="${CONCORD_SERVER_BIND:-}"
BASE_PATH="${CONCORD_SERVER_PATH:-}"
WEB_SECRET="${CONCORD_WEB_SECRET:-}"
DATA_DIR="${CONCORD_DATA_DIR:-}"
PROXY="${CONCORD_PROXY:-}"
MIRROR="${CONCORD_GITHUB_MIRROR:-}"

ENABLE_BBR=0
ENABLE_SWAP=0
INSTALL_ACME=0
NO_START=0

PORT_EXPLICIT=0
BIND_EXPLICIT=0
PATH_EXPLICIT=0
SECRET_EXPLICIT=0
DATA_DIR_EXPLICIT=0

SERVICE_NAME="concord-server"
SERVICE_FILE="/etc/systemd/system/${SERVICE_NAME}.service"
ENV_DIR="/etc/concord-server"
ENV_FILE="${ENV_DIR}/env"
BIN_DIR="/usr/local/bin"
LIB_DIR="/usr/local/lib/concord-server"
SHARE_DIR="/usr/local/share/concord-server"

info()  { printf '\033[1;34m[INFO]\033[0m %s\n' "$*"; }
ok()    { printf '\033[1;32m[OK]\033[0m %s\n' "$*"; }
warn()  { printf '\033[1;33m[WARN]\033[0m %s\n' "$*"; }
error() { printf '\033[1;31m[ERROR]\033[0m %s\n' "$*" >&2; }
die()   { error "$*"; exit 1; }

usage() {
  cat <<'EOF'
Usage: install.sh [OPTIONS]

Install or upgrade concord-server natively on Linux (systemd).
Ships a static Rust control plane + Concord Rust core (musl + jemalloc low-RSS)
with a self-contained musl runtime so it works on Debian 11/12/13, Ubuntu 20-24,
Alpine, Rocky, and AlmaLinux without glibc version conflicts.

Options:
  --port <PORT>          Panel HTTP port (default: 2053)
  --bind <IP>            Panel bind address (default: 0.0.0.0; use 127.0.0.1 for SSH-tunnel-only)
  --path <PATH>          Secret panel URL prefix (e.g. /my-panel; auto-generated if omitted on fresh install)
  --no-path              Serve panel at root path /
  --secret <SECRET>      Panel login secret (auto-generated high-entropy password if omitted)
  --data-dir <DIR>       Persistent data directory (default: /var/lib/concord-server)
  --bbr                  Enable BBR + FQ + QUIC UDP buffer sysctl tuning (512MB VPS safe)
  --swap                 Create a 512MB swapfile if host RAM <= 1GB and swap is 0
  --acme                 Install lightweight acme.sh for Let's Encrypt / ZeroSSL auto-renewal
  --version <TAG>        Release tag to install (default: latest)
  --proxy <URL>          HTTP/HTTPS/SOCKS5 proxy for curl
  --mirror <URL>         Optional GitHub download mirror prefix
  --no-start             Install binaries and service unit without starting
  -h, --help             Show this help message
EOF
}

NO_PATH=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --port)      [[ $# -ge 2 ]] || die "--port requires a value"; WEB_PORT="$2"; PORT_EXPLICIT=1; shift 2 ;;
    --bind)      [[ $# -ge 2 ]] || die "--bind requires a value"; BIND_HOST="$2"; BIND_EXPLICIT=1; shift 2 ;;
    --path)      [[ $# -ge 2 ]] || die "--path requires a value"; BASE_PATH="$2"; PATH_EXPLICIT=1; shift 2 ;;
    --no-path)   NO_PATH=1; BASE_PATH=""; PATH_EXPLICIT=1; shift ;;
    --secret)    [[ $# -ge 2 ]] || die "--secret requires a value"; WEB_SECRET="$2"; SECRET_EXPLICIT=1; shift 2 ;;
    --data-dir)  [[ $# -ge 2 ]] || die "--data-dir requires a value"; DATA_DIR="$2"; DATA_DIR_EXPLICIT=1; shift 2 ;;
    --bbr)       ENABLE_BBR=1; shift ;;
    --swap)      ENABLE_SWAP=1; shift ;;
    --acme)      INSTALL_ACME=1; shift ;;
    --version)   [[ $# -ge 2 ]] || die "--version requires a value"; VERSION="$2"; shift 2 ;;
    --proxy)     [[ $# -ge 2 ]] || die "--proxy requires a value"; PROXY="$2"; shift 2 ;;
    --mirror)    [[ $# -ge 2 ]] || die "--mirror requires a value"; MIRROR="$2"; shift 2 ;;
    --no-start)  NO_START=1; shift ;;
    -h|--help)   usage; exit 0 ;;
    *)           die "Unknown option: $1 (use --help for usage)" ;;
  esac
done

[[ "$(uname -s)" == "Linux" ]] || die "This installer only supports Linux."
[[ "$(id -u)" -eq 0 ]] || die "Please run as root (e.g. curl ... | sudo bash)."

for cmd in curl tar sha256sum install; do
  command -v "$cmd" >/dev/null 2>&1 || die "Required command not found: $cmd"
done

HAS_SYSTEMD=0
if command -v systemctl >/dev/null 2>&1 && [[ -d /run/systemd/system ]]; then
  HAS_SYSTEMD=1
elif [[ "$NO_START" -eq 0 ]]; then
  die "systemd is required (or pass --no-start to install binaries without starting)."
fi

detect_arch() {
  case "$(uname -m)" in
    x86_64|amd64)  echo "amd64" ;;
    aarch64|arm64) echo "arm64" ;;
    *) die "Unsupported architecture: $(uname -m) (supported: amd64, arm64)" ;;
  esac
}

ARCH="$(detect_arch)"
ASSET_NAME="concord-server-linux-${ARCH}.tar.gz"

build_download_url() {
  local path="$1"
  local base="https://github.com/${REPO}/releases"
  local full
  if [[ "$VERSION" == "latest" ]]; then
    full="${base}/latest/download/${path}"
  else
    full="${base}/download/${VERSION}/${path}"
  fi
  if [[ -n "$MIRROR" ]]; then
    echo "${MIRROR%/}/${full}"
  else
    echo "$full"
  fi
}

CURL_ARGS=(-fsSL --retry 5 --retry-delay 2 --connect-timeout 15)
[[ -n "$PROXY" ]] && CURL_ARGS+=(-x "$PROXY")

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

ASSET_URL="$(build_download_url "$ASSET_NAME")"
SUMS_URL="$(build_download_url "SHA256SUMS")"

info "Downloading ${ASSET_NAME} (version=${VERSION}, arch=${ARCH})..."
curl "${CURL_ARGS[@]}" "$ASSET_URL" -o "${TMP_DIR}/${ASSET_NAME}" || die "Failed to download ${ASSET_URL}"
curl "${CURL_ARGS[@]}" "$SUMS_URL" -o "${TMP_DIR}/SHA256SUMS" || die "Failed to download ${SUMS_URL}"

info "Verifying SHA256 checksum..."
(
  cd "$TMP_DIR"
  grep -F " ${ASSET_NAME}" SHA256SUMS | sha256sum -c -
) || die "SHA256 verification failed for ${ASSET_NAME}"
ok "SHA256 checksum verified."

tar -xzf "${TMP_DIR}/${ASSET_NAME}" -C "$TMP_DIR"
[[ -f "${TMP_DIR}/concord-serverd" ]] || die "Release archive missing concord-serverd binary."
[[ -f "${TMP_DIR}/concord-core" ]] || die "Release archive missing concord-core binary."

IS_UPGRADE=0
if [[ -f "${BIN_DIR}/concord-serverd" || -f "$SERVICE_FILE" ]]; then
  IS_UPGRADE=1
fi
if [[ "$HAS_SYSTEMD" -eq 1 ]] && systemctl is-active --quiet "$SERVICE_NAME" 2>/dev/null; then
  info "Stopping existing ${SERVICE_NAME} service before upgrading..."
  systemctl stop "$SERVICE_NAME"
fi

info "Installing Concord Server binaries & self-contained low-RSS musl runtime..."
install -d -m 0755 "$BIN_DIR" "$LIB_DIR" "${LIB_DIR}/musl" "$SHARE_DIR" "${SHARE_DIR}/seed" "$ENV_DIR"
install -m 0755 "${TMP_DIR}/concord-serverd" "${BIN_DIR}/concord-serverd"
install -m 0755 "${TMP_DIR}/concord-core" "${SHARE_DIR}/seed/concord-core"

if [[ -d "${TMP_DIR}/musl" ]]; then
  cp -a "${TMP_DIR}/musl/." "${LIB_DIR}/musl/"
  chmod 0755 "${LIB_DIR}/musl/"* 2>/dev/null || true
fi

if [[ -f "${TMP_DIR}/concord-version" ]]; then
  install -m 0644 "${TMP_DIR}/concord-version" "${SHARE_DIR}/seed/concord-version"
fi

if [[ -f "${TMP_DIR}/concord-server-cli.sh" ]]; then
  install -m 0755 "${TMP_DIR}/concord-server-cli.sh" "${BIN_DIR}/concord-server"
fi
if [[ -f "${TMP_DIR}/uninstall.sh" ]]; then
  install -m 0755 "${TMP_DIR}/uninstall.sh" "${BIN_DIR}/concord-server-uninstall"
fi

# Preserve existing config on upgrade
read_env_key() {
  local key="$1"
  [[ -f "$ENV_FILE" ]] || return 0
  grep -E "^${key}=" "$ENV_FILE" 2>/dev/null | tail -n1 | cut -d'=' -f2- || true
}

upsert_env_key() {
  local key="$1" val="$2"
  touch "$ENV_FILE"
  if grep -q "^${key}=" "$ENV_FILE" 2>/dev/null; then
    local escaped
    escaped="$(printf '%s' "$val" | sed 's/[&/\]/\\&/g')"
    sed -i "s|^${key}=.*|${key}=${escaped}|" "$ENV_FILE"
  else
    printf '%s=%s\n' "$key" "$val" >> "$ENV_FILE"
  fi
}

rand_str() {
  local n="$1"
  tr -dc 'A-Za-z0-9' </dev/urandom | head -c "$n" || true
}

EXISTING_PORT="$(read_env_key CONCORD_SERVER_PORT)"
EXISTING_BIND="$(read_env_key CONCORD_SERVER_BIND)"
EXISTING_PATH="$(read_env_key CONCORD_SERVER_PATH)"
EXISTING_DIR="$(read_env_key CONCORD_DATA_DIR)"

[[ "$PORT_EXPLICIT" -eq 0 ]] && WEB_PORT="${EXISTING_PORT:-2053}"
[[ "$BIND_EXPLICIT" -eq 0 ]] && BIND_HOST="${EXISTING_BIND:-0.0.0.0}"
[[ "$DATA_DIR_EXPLICIT" -eq 0 ]] && DATA_DIR="${EXISTING_DIR:-/var/lib/concord-server}"

if [[ "$PATH_EXPLICIT" -eq 0 ]]; then
  if [[ "$IS_UPGRADE" -eq 1 ]]; then
    BASE_PATH="${EXISTING_PATH}"
  else
    BASE_PATH="/$(rand_str 10)"
  fi
fi

install -d -m 0750 "$DATA_DIR" "${DATA_DIR}/bin" "${DATA_DIR}/state" "${DATA_DIR}/concord" "${DATA_DIR}/concord/certs"

upsert_env_key CONCORD_SERVER_PORT "$WEB_PORT"
upsert_env_key CONCORD_SERVER_BIND "$BIND_HOST"
upsert_env_key CONCORD_SERVER_PATH "$BASE_PATH"
upsert_env_key CONCORD_DATA_DIR "$DATA_DIR"
upsert_env_key CONCORD_SEED_DIR "${SHARE_DIR}/seed"
upsert_env_key CONCORD_MUSL_DIR "${LIB_DIR}/musl"
upsert_env_key CONCORD_SERVER_WORKERS "2"
if [[ "$SECRET_EXPLICIT" -eq 1 && -n "$WEB_SECRET" ]]; then
  upsert_env_key CONCORD_WEB_SECRET "$WEB_SECRET"
fi
chmod 0600 "$ENV_FILE"

# Optional BBR + FQ + QUIC UDP Buffer Tuning (512MB VPS Safe)
if [[ "$ENABLE_BBR" -eq 1 ]]; then
  info "Applying BBR + FQ + QUIC UDP buffer kernel optimization..."
  modprobe tcp_bbr 2>/dev/null || true
  MEM_KB="$(awk '/MemTotal:/ {print $2}' /proc/meminfo 2>/dev/null || echo 524288)"
  if [[ "$MEM_KB" -le 786432 ]]; then
    BUF_CAP=8388608
  else
    BUF_CAP=16777216
  fi
  cat > /etc/sysctl.d/99-concord-server.conf <<EOF
# Managed by concord-server
net.core.default_qdisc = fq
net.ipv4.tcp_congestion_control = bbr
net.ipv4.tcp_fastopen = 3
net.ipv4.tcp_mtu_probing = 1
net.ipv4.tcp_slow_start_after_idle = 0
net.core.rmem_max = ${BUF_CAP}
net.core.wmem_max = ${BUF_CAP}
net.core.rmem_default = 262144
net.core.wmem_default = 262144
net.ipv4.udp_rmem_min = 16384
net.ipv4.udp_wmem_min = 16384
EOF
  sysctl -p /etc/sysctl.d/99-concord-server.conf >/dev/null 2>&1 || warn "Some sysctl keys were skipped by this kernel."
  ok "Kernel BBR & QUIC tuning applied (buf_cap=${BUF_CAP})."
fi

# Optional 512MB Swap Guard for Low-RAM VPS
if [[ "$ENABLE_SWAP" -eq 1 ]]; then
  SWAP_KB="$(awk '/SwapTotal:/ {print $2}' /proc/meminfo 2>/dev/null || echo 0)"
  if [[ "$SWAP_KB" -eq 0 && ! -f /swapfile ]]; then
    info "Creating 512MB swapfile safety net..."
    fallocate -l 512M /swapfile 2>/dev/null || dd if=/dev/zero of=/swapfile bs=1M count=512 status=none
    chmod 600 /swapfile
    mkswap /swapfile >/dev/null
    swapon /swapfile
    grep -q '^/swapfile ' /etc/fstab || echo '/swapfile none swap sw 0 0' >> /etc/fstab
    ok "512MB swapfile enabled."
  else
    info "Swap already present (${SWAP_KB} KiB); skipping swapfile creation."
  fi
fi

# Optional lightweight acme.sh installation
if [[ "$INSTALL_ACME" -eq 1 ]]; then
  if [[ ! -x /root/.acme.sh/acme.sh ]]; then
    info "Installing acme.sh (lightweight ACME client for TLS auto-renewal)..."
    if curl "${CURL_ARGS[@]}" https://get.acme.sh | HOME=/root sh -s email=concord@localhost; then
      ok "acme.sh installed (/root/.acme.sh/acme.sh)."
    else
      warn "acme.sh installation failed; you can install it manually later."
    fi
  else
    ok "acme.sh already installed."
  fi
fi

# Auto-open panel port in host firewall when binding publicly
PANEL_FW_MSG=""
if [[ "$BIND_HOST" != "127.0.0.1" && "$BIND_HOST" != "::1" && "$BIND_HOST" != "localhost" ]]; then
  if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
    ufw allow "${WEB_PORT}/tcp" >/dev/null 2>&1 && PANEL_FW_MSG="ufw (${WEB_PORT}/tcp)"
  elif command -v firewall-cmd >/dev/null 2>&1 && [[ "$(firewall-cmd --state 2>/dev/null || true)" == "running" ]]; then
    firewall-cmd --add-port="${WEB_PORT}/tcp" >/dev/null 2>&1 || true
    firewall-cmd --permanent --add-port="${WEB_PORT}/tcp" >/dev/null 2>&1 && PANEL_FW_MSG="firewalld (${WEB_PORT}/tcp)"
  elif command -v iptables >/dev/null 2>&1; then
    for ipt in iptables ip6tables; do
      command -v "$ipt" >/dev/null 2>&1 || continue
      if ! "$ipt" -C INPUT -p tcp --dport "$WEB_PORT" -j ACCEPT 2>/dev/null; then
        "$ipt" -I INPUT 1 -p tcp --dport "$WEB_PORT" -j ACCEPT 2>/dev/null || true
      fi
    done
    command -v netfilter-persistent >/dev/null 2>&1 && netfilter-persistent save >/dev/null 2>&1 || true
    PANEL_FW_MSG="iptables (${WEB_PORT}/tcp)"
  fi
fi

# Install hardened systemd unit with 512MB VPS memory guardrails
if [[ "$HAS_SYSTEMD" -eq 1 ]]; then
  cat > "$SERVICE_FILE" <<EOF
[Unit]
Description=Concord Server — Ultra-Lightweight Rust Proxy Panel & Core
Documentation=https://github.com/${REPO}
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
EnvironmentFile=${ENV_FILE}
ExecStart=${BIN_DIR}/concord-serverd
Restart=on-failure
RestartSec=3s
LimitNOFILE=65535
MemoryHigh=180M
MemoryMax=300M
AmbientCapabilities=CAP_NET_BIND_SERVICE

[Install]
WantedBy=multi-user.target
EOF

  systemctl daemon-reload
  systemctl enable "$SERVICE_NAME" >/dev/null 2>&1 || true

  if [[ "$NO_START" -eq 0 ]]; then
    info "Starting ${SERVICE_NAME}..."
    systemctl start "$SERVICE_NAME"
    sleep 2
    if systemctl is-active --quiet "$SERVICE_NAME"; then
      ok "${SERVICE_NAME} is running!"
    else
      warn "${SERVICE_NAME} did not stay active. Inspect logs with: journalctl -u ${SERVICE_NAME} -n 50"
    fi
  fi
fi

SECRET_DISPLAY="(from CONCORD_WEB_SECRET)"
if [[ -f "${DATA_DIR}/state/web_secret" ]]; then
  SECRET_DISPLAY="$(tr -d ' \r\n' < "${DATA_DIR}/state/web_secret")"
elif [[ -n "$WEB_SECRET" ]]; then
  SECRET_DISPLAY="$WEB_SECRET"
fi

PUBLIC_IP="$(curl -fsS --connect-timeout 3 https://api.ipify.org 2>/dev/null || echo '<SERVER_IP>')"

echo ""
echo "========================================================================="
ok "Concord Server installation complete!"
echo "  Panel URL   : http://${PUBLIC_IP}:${WEB_PORT}${BASE_PATH}/"
if [[ "$BIND_HOST" == "127.0.0.1" ]]; then
  echo "  SSH Tunnel  : ssh -N -L ${WEB_PORT}:127.0.0.1:${WEB_PORT} root@${PUBLIC_IP}"
else
  [[ -n "$PANEL_FW_MSG" ]] && echo "  Firewall    : Opened ${PANEL_FW_MSG} automatically"
  echo "  Cloud Note  : If using Oracle OCI / AWS / Aliyun / Tencent Cloud, also allow TCP ${WEB_PORT} in your cloud Security List / Security Group."
fi
echo "  Panel Secret: ${SECRET_DISPLAY}"
echo "  Config Env  : ${ENV_FILE}"
echo "  Data Dir    : ${DATA_DIR}"
echo "  CLI Helper  : concord-server (status | restart | logs | info | upgrade-core | upgrade | uninstall)"
echo "========================================================================="
