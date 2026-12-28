#!/usr/bin/env bash
set -euo pipefail

SERVICE_NAME="concord-server"
ENV_FILE="/etc/concord-server/env"

read_env() {
  local key="$1" def="${2:-}"
  if [[ -f "$ENV_FILE" ]]; then
    local val
    val="$(grep -E "^${key}=" "$ENV_FILE" 2>/dev/null | tail -n1 | cut -d'=' -f2- || true)"
    [[ -n "$val" ]] && { echo "$val"; return; }
  fi
  echo "$def"
}

cmd="${1:-help}"
case "$cmd" in
  status)
    systemctl status "$SERVICE_NAME" --no-pager
    ;;
  start|stop|restart)
    systemctl "$cmd" "$SERVICE_NAME"
    systemctl status "$SERVICE_NAME" --no-pager -n 5
    ;;
  logs)
    journalctl -u "$SERVICE_NAME" -f -n 80
    ;;
  info)
    PORT="$(read_env CONCORD_SERVER_PORT 2053)"
    BIND="$(read_env CONCORD_SERVER_BIND 0.0.0.0)"
    PATH_PREFIX="$(read_env CONCORD_SERVER_PATH '')"
    DATA_DIR="$(read_env CONCORD_DATA_DIR /var/lib/concord-server)"
    SECRET="$(read_env CONCORD_WEB_SECRET '')"
    if [[ -z "$SECRET" && -f "${DATA_DIR}/state/web_secret" ]]; then
      SECRET="$(tr -d ' \r\n' < "${DATA_DIR}/state/web_secret")"
    fi
    echo "Service : ${SERVICE_NAME} ($(systemctl is-active "$SERVICE_NAME" 2>/dev/null || echo inactive))"
    TLS_MODE="$(read_env CONCORD_PANEL_TLS off)"
    SCHEME="http"; [[ "$TLS_MODE" != "off" ]] && SCHEME="https"
    echo "Listen  : ${SCHEME}://${BIND}:${PORT}${PATH_PREFIX} (panel TLS: ${TLS_MODE})"
    echo "Secret  : ${SECRET:-<not set>}"
    echo "Data    : ${DATA_DIR}"
    ;;
  reset-secret)
    DATA_DIR="$(read_env CONCORD_DATA_DIR /var/lib/concord-server)"
    NEW_SECRET="${2:-$(tr -dc 'A-Za-z0-9' </dev/urandom | head -c 20)}"
    if grep -q '^CONCORD_WEB_SECRET=' "$ENV_FILE" 2>/dev/null; then
      sed -i "s|^CONCORD_WEB_SECRET=.*|CONCORD_WEB_SECRET=${NEW_SECRET}|" "$ENV_FILE"
    else
      printf '%s\n' "$NEW_SECRET" > "${DATA_DIR}/state/web_secret"
      chmod 600 "${DATA_DIR}/state/web_secret"
    fi
    systemctl restart "$SERVICE_NAME"
    echo "New Panel Secret: ${NEW_SECRET}"
    ;;
  bbr)
    curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | bash -s -- --bbr --no-start
    ;;
  upgrade-core)
    PORT="$(read_env CONCORD_SERVER_PORT 2053)"
    PATH_PREFIX="$(read_env CONCORD_SERVER_PATH '')"
    DATA_DIR="$(read_env CONCORD_DATA_DIR /var/lib/concord-server)"
    SECRET="$(read_env CONCORD_WEB_SECRET '')"
    if [[ -z "$SECRET" && -f "${DATA_DIR}/state/web_secret" ]]; then
      SECRET="$(tr -d ' \r\n' < "${DATA_DIR}/state/web_secret")"
    fi
    TARGET_VER="${2:-latest}"
    echo "Upgrading persisted Concord core in ${DATA_DIR}/bin (version=${TARGET_VER})..."
    curl -kfsSL -X POST \
      -H "Authorization: Bearer ${SECRET}" \
      -H "Content-Type: application/json" \
      -d "{\"version\":\"${TARGET_VER}\"}" \
      "$( [[ "$(read_env CONCORD_PANEL_TLS off)" != "off" ]] && echo https || echo http )://127.0.0.1:${PORT}${PATH_PREFIX}/api/core/upgrade"
    echo ""
    ;;
  upgrade)
    curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | bash
    ;;
  uninstall)
    shift || true
    exec /usr/local/bin/concord-server-uninstall "$@"
    ;;
  *)
    cat <<'EOF'
Concord Server CLI Manager

Usage: concord-server <command>

Commands:
  status                 Show systemd service status
  start | stop | restart Control service lifecycle
  logs                   Follow live systemd journal logs
  info                   Print Panel URL, Secret, and Data Dir
  reset-secret [SECRET]  Rotate Web UI password (auto-generates if omitted)
  upgrade-core [TAG]     Upgrade persisted Concord core in-place (SHA256 verified)
  upgrade                Upgrade concord-server panel & runtime in-place
  uninstall [--purge]    Remove concord-server (--purge also deletes data)
EOF
    ;;
esac
