#!/usr/bin/env bash
set -euo pipefail

PURGE=0
for arg in "$@"; do
  case "$arg" in
    --purge) PURGE=1 ;;
    -h|--help)
      echo "Usage: uninstall.sh [--purge]"
      echo "  --purge   Also delete /etc/concord-server, data dir (/var/lib/concord-server), and sysctl/bbr tuning"
      exit 0 ;;
  esac
done

[[ "$(id -u)" -eq 0 ]] || { echo "Please run as root." >&2; exit 1; }

DATA_DIR="/var/lib/concord-server"
if [[ -f /etc/concord-server/env ]]; then
  ENV_DATA_DIR="$(grep -E '^CONCORD_DATA_DIR=' /etc/concord-server/env 2>/dev/null | tail -n1 | cut -d'=' -f2- | tr -d ' \r\n' || true)"
  if [[ -n "$ENV_DATA_DIR" && "$ENV_DATA_DIR" != "/" ]]; then
    DATA_DIR="$ENV_DATA_DIR"
  fi
fi

SERVICE_NAME="concord-server"
if command -v systemctl >/dev/null 2>&1 && [[ -d /run/systemd/system ]]; then
  systemctl stop "$SERVICE_NAME" 2>/dev/null || true
  systemctl disable "$SERVICE_NAME" 2>/dev/null || true
  rm -f "/etc/systemd/system/${SERVICE_NAME}.service"
  systemctl daemon-reload
fi

rm -f /usr/local/bin/concord-serverd \
      /usr/local/bin/concord-core-run \
      /usr/local/bin/concord-server \
      /usr/local/bin/concord-server-uninstall
rm -rf /usr/local/lib/concord-server /usr/local/share/concord-server

if [[ "$PURGE" -eq 1 ]]; then
  rm -rf /etc/concord-server "$DATA_DIR" /etc/sysctl.d/99-concord-server.conf /etc/modules-load.d/99-concord-bbr.conf
  echo "[OK] concord-server and all state/config/certificates purged."
else
  echo "[OK] concord-server binaries removed. Data preserved in ${DATA_DIR}."
  echo "     To also remove all config/data/certs now, run:"
  echo "       rm -rf /etc/concord-server \"${DATA_DIR}\" /etc/sysctl.d/99-concord-server.conf /etc/modules-load.d/99-concord-bbr.conf"
fi
