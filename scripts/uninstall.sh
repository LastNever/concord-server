#!/usr/bin/env bash
set -euo pipefail

PURGE=0
for arg in "$@"; do
  case "$arg" in
    --purge) PURGE=1 ;;
    -h|--help)
      echo "Usage: uninstall.sh [--purge]"
      echo "  --purge   Also delete /etc/concord-server, /var/lib/concord-server, and sysctl tuning"
      exit 0 ;;
  esac
done

[[ "$(id -u)" -eq 0 ]] || { echo "Please run as root." >&2; exit 1; }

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
  rm -rf /etc/concord-server /var/lib/concord-server /etc/sysctl.d/99-concord-server.conf
  echo "[OK] concord-server and all state/config/certificates purged."
else
  echo "[OK] concord-server binaries removed. Data preserved in /var/lib/concord-server (re-run with --purge to delete)."
fi
