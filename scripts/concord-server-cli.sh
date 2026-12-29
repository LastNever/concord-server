#!/usr/bin/env bash
# Concord Server CLI — human + AI friendly.
# Config changes go through the local panel API (same logic as Web UI),
# never by reinstalling. Most commands accept --json for machine parsing.
# Exit codes: 0 ok, 2 usage error, 1 execution failure.
set -uo pipefail

SERVICE_NAME="concord-server"
ENV_FILE="/etc/concord-server/env"
JSON=0
ARGS=()
for a in "$@"; do
  if [[ "$a" == "--json" ]]; then JSON=1; else ARGS+=("$a"); fi
done
set -- "${ARGS[@]:-}"

read_env() {
  local key="$1" def="${2:-}"
  if [[ -f "$ENV_FILE" ]]; then
    local val
    val="$(grep -E "^${key}=" "$ENV_FILE" 2>/dev/null | tail -n1 | cut -d'=' -f2- || true)"
    [[ -n "$val" ]] && { echo "$val"; return; }
  fi
  echo "$def"
}

PORT="$(read_env CONCORD_SERVER_PORT 2053)"
BIND="$(read_env CONCORD_SERVER_BIND 0.0.0.0)"
PATH_PREFIX="$(read_env CONCORD_SERVER_PATH '')"
DATA_DIR="$(read_env CONCORD_DATA_DIR /var/lib/concord-server)"
SECRET="$(read_env CONCORD_WEB_SECRET '')"
if [[ -z "$SECRET" && -f "${DATA_DIR}/state/web_secret" ]]; then
  SECRET="$(tr -d ' \r\n' < "${DATA_DIR}/state/web_secret")"
fi

# Panel scheme: probe HTTPS first, fall back to HTTP (reverse-proxy mode).
api_base() {
  if curl -ks --max-time 2 "https://127.0.0.1:${PORT}${PATH_PREFIX}/api/health" >/dev/null 2>&1; then
    echo "https://127.0.0.1:${PORT}${PATH_PREFIX}"
  else
    echo "http://127.0.0.1:${PORT}${PATH_PREFIX}"
  fi
}

# api METHOD PATH [JSON_BODY] -> prints response body; exit 1 on HTTP error
api() {
  local method="$1" path="$2" body="${3:-}"
  local base; base="$(api_base)"
  local out code
  if [[ -n "$body" ]]; then
    out="$(curl -ks --max-time 120 -w $'\n%{http_code}' -X "$method" \
      -H "Authorization: Bearer ${SECRET}" -H "Content-Type: application/json" \
      -d "$body" "${base}${path}")"
  else
    out="$(curl -ks --max-time 120 -w $'\n%{http_code}' -X "$method" \
      -H "Authorization: Bearer ${SECRET}" "${base}${path}")"
  fi
  code="${out##*$'\n'}"
  out="${out%$'\n'*}"
  echo "$out"
  [[ "$code" =~ ^2 ]] || return 1
}

# Pretty-print JSON when not --json and python3 exists; else raw.
emit() {
  if [[ "$JSON" -eq 1 ]]; then cat; echo; return; fi
  if command -v python3 >/dev/null 2>&1; then
    python3 -m json.tool 2>/dev/null || cat
  else cat; fi
  echo
}

usage() {
  cat <<'EOF'
Concord Server CLI — manage everything without reinstalling / 无需重装管理面板、证书与节点
Most commands accept --json (stable fields, for scripts & AI) / 多数命令支持 --json 输出

Service / 服务管理:
  status | start | stop | restart | logs
  info [--json]              Panel URL, TLS mode, cert expiry, node count / 查看面板地址、TLS 模式、证书与节点信息
  doctor [--json]            Self-check: service, panel, core, certs, ports / 一键自检服务、面板与核心状态
  reset-secret [SECRET]      Rotate panel login password / 重置面板登录密码
  upgrade | upgrade-core [TAG]  Upgrade panel or Concord core / 升级面板或 Concord 核心
  uninstall [--purge]        Uninstall (--purge deletes all data) / 卸载（--purge 同时清空数据）

Panel HTTPS / 面板 HTTPS（模式 A 自签 / B 已有证书 / C ACME / D 反代）:
  tls status [--json]        Show current panel TLS mode & cert / 查看面板当前 HTTPS 模式与证书
  tls self-signed            Mode A: self-signed (access via IP) / 模式 A：自签证书（纯 IP 访问）
  tls use-cert <id|domain>   Mode B: use a managed/existing cert / 模式 B：使用已有托管证书
  tls acme <domain> [--http | --dns <provider> --dns-env K=V ...]
                             Mode C: issue formal cert + auto-renew / 模式 C：ACME 申请并自动续期
  tls ip [PUBLIC_IP]         Issue free Let's Encrypt short-lived IP cert (TCP :80) & apply / 免费签发纯 IP 正式证书并一键应用
  tls off                    Mode D: plain HTTP behind reverse proxy / 模式 D：明文 HTTP（反代模式）
  tls auto                   Auto: applied cert if any, else self-signed / 自动模式

Certificates / 证书管理:
  cert list [--json]         List all managed certificates / 查看所有已有证书
  cert link <domain> --cert /path/fullchain.pem --key /path/privkey.pem
                             Link existing host cert (e.g. 1Panel, auto-sync) / 关联本机已有证书（自动同步）
  cert self-signed <domain>  Generate a self-signed cert / 生成自签证书
  cert apply <id|domain> [--prefix sub] [--no-panel]
                             One-click apply to nodes (+ panel HTTPS) / 一键应用到节点（并联动面板 HTTPS）
  cert unapply               Clear global applied domain lock / 解除全站域名锁定
  cert renew <id|domain>     Renew ACME cert or resync local cert / 立即续期或重新同步
  cert delete <id|domain>    Delete a certificate / 删除证书

Nodes / 节点管理:
  inbound list [--json]      List all inbound nodes / 查看所有入站节点
  inbound toggle <id>        Enable/disable a node / 启用或停用节点
  inbound delete <id>        Delete a node / 删除节点
  inbound export <id> [--json]  Export share URI & Clash YAML / 导出节点分享链接与配置

System / 系统与网络:
  settings get [--json]      Show panel settings / 查看系统设置
  bbr [on|off]               Enable or disable BBR + QUIC tuning / 开启或停止 BBR + QUIC 加速调优
EOF
}

cmd="${1:-help}"; shift || true
case "$cmd" in
  status) systemctl status "$SERVICE_NAME" --no-pager ;;
  start|stop|restart)
    systemctl "$cmd" "$SERVICE_NAME" && systemctl status "$SERVICE_NAME" --no-pager -n 5 ;;
  logs) journalctl -u "$SERVICE_NAME" -f -n 80 ;;
  info)
    if [[ "$JSON" -eq 1 ]]; then
      TLS_JSON="$(api GET /api/panel-tls || echo '{}')"
      INB_JSON="$(api GET /api/inbounds || echo '{}')"
      python3 - "$PORT" "$PATH_PREFIX" "$DATA_DIR" "$TLS_JSON" "$INB_JSON" <<'PY'
import json, sys, subprocess
port, path, data, tls, inb = sys.argv[1:6]
try: tls = json.loads(tls)
except Exception: tls = {}
try: inb = json.loads(inb)
except Exception: inb = {}
active = subprocess.run(["systemctl","is-active","concord-server"],
                        capture_output=True, text=True).stdout.strip()
print(json.dumps({
  "service": active, "port": int(port), "path": path, "dataDir": data,
  "panelTls": tls,
  "inboundCount": len(inb.get("inbounds", [])),
  "appliedDomain": inb.get("appliedDomain", ""),
}, ensure_ascii=False))
PY
    else
      echo "Service / 服务状态 : ${SERVICE_NAME} ($(systemctl is-active "$SERVICE_NAME" 2>/dev/null || echo inactive))"
      echo "Listen  / 监听端口 : port ${PORT}, path ${PATH_PREFIX:-/} (run 'concord-server tls status' for HTTPS mode)"
      echo "Secret  / 登录密码 : ${SECRET:-<not set>}"
      echo "Data    / 数据目录 : ${DATA_DIR}"
      api GET /api/panel-tls | emit || true
    fi
    ;;
  doctor)
    SVC="$(systemctl is-active "$SERVICE_NAME" 2>/dev/null || echo inactive)"
    BASE="$(api_base)"
    HEALTH="$(curl -ks --max-time 3 "${BASE}/api/health" || echo unreachable)"
    TLS_JSON="$(api GET /api/panel-tls || echo '{}')"
    CORE_JSON="$(api GET /api/core/status || echo '{}')"
    if [[ "$JSON" -eq 1 ]]; then
      python3 - "$SVC" "$BASE" "$HEALTH" "$TLS_JSON" "$CORE_JSON" <<'PY'
import json, sys
svc, base, health, tls, core = sys.argv[1:6]
def load(x):
    try: return json.loads(x)
    except Exception: return {"raw": x}
print(json.dumps({"service": svc, "panelBase": base, "health": load(health),
                  "panelTls": load(tls), "core": load(core)}, ensure_ascii=False))
PY
    else
      echo "Service / 服务状态 : $SVC"
      echo "Panel   / 面板探活 : $BASE -> $HEALTH"
      echo "TLS     / 面板证书 :"
      echo "$TLS_JSON" | emit
      echo "Core    / 代理核心 :"
      echo "$CORE_JSON" | emit
    fi
    [[ "$SVC" == "active" ]] || exit 1
    ;;
  tls)
    sub="${1:-status}"; shift || true
    # Clear any legacy CONCORD_PANEL_TLS env override so Web/CLI switches persist across restarts
    clear_panel_tls_env() {
      if [[ -w "$ENV_FILE" ]] && grep -q '^CONCORD_PANEL_TLS=' "$ENV_FILE" 2>/dev/null; then
        sed -i '/^CONCORD_PANEL_TLS=/d' "$ENV_FILE" 2>/dev/null || true
      fi
    }
    case "$sub" in
      status) api GET /api/panel-tls | emit ;;
      self-signed) clear_panel_tls_env; api PUT /api/panel-tls '{"mode":"self-signed"}' | emit ;;
      off) clear_panel_tls_env; api PUT /api/panel-tls '{"mode":"off"}' | emit ;;
      auto) clear_panel_tls_env; api PUT /api/panel-tls '{"mode":""}' | emit ;;
      use-cert)
        [[ $# -ge 1 ]] || { echo "usage: tls use-cert <domain>" >&2; exit 2; }
        clear_panel_tls_env
        api PUT /api/panel-tls "{\"mode\":\"cert\",\"domain\":\"$1\"}" | emit ;;
      acme)
        [[ $# -ge 1 ]] || { echo "usage: tls acme <domain> [--http|--dns provider --dns-env K=V]" >&2; exit 2; }
        DOMAIN="$1"; shift
        MODE="acme-http"; PROVIDER=""; DNS_ENV="{}"
        while [[ $# -gt 0 ]]; do
          case "$1" in
            --http) MODE="acme-http"; shift ;;
            --dns) MODE="acme-dns"; PROVIDER="${2:-}"; shift 2 ;;
            --dns-env)
              KV="${2:-}"; K="${KV%%=*}"; V="${KV#*=}"
              DNS_ENV="$(python3 -c 'import json,sys; d=json.loads(sys.argv[1]); d[sys.argv[2]]=sys.argv[3]; print(json.dumps(d))' "$DNS_ENV" "$K" "$V")"
              shift 2 ;;
            *) echo "unknown option: $1" >&2; exit 2 ;;
          esac
        done
        BODY="$(python3 -c 'import json,sys; print(json.dumps({"domain":sys.argv[1],"mode":sys.argv[2],"dnsProvider":sys.argv[3],"dnsEnv":json.loads(sys.argv[4]),"autoRenew":True}))' "$DOMAIN" "$MODE" "$PROVIDER" "$DNS_ENV")"
        clear_panel_tls_env
        api POST /api/certs/acme "$BODY" | emit || exit 1
        api POST "/api/certs/${DOMAIN}/apply" '{"panel":true}' | emit ;;
      ip)
        TARGET_IP="${1:-}"
        if [[ -z "$TARGET_IP" ]]; then
          TARGET_IP="$(curl -fsS --connect-timeout 5 https://api.ipify.org 2>/dev/null || true)"
        fi
        [[ -n "$TARGET_IP" ]] || { echo "usage / 用法: tls ip <PUBLIC_IP>" >&2; exit 2; }
        BODY="$(python3 -c 'import json,sys; print(json.dumps({"domain":sys.argv[1],"mode":"acme-http","ca":"letsencrypt","autoRenew":True}))' "$TARGET_IP")"
        clear_panel_tls_env
        api POST /api/certs/acme "$BODY" | emit || exit 1
        api POST "/api/certs/${TARGET_IP}/apply" '{"panel":true}' | emit ;;
      *) echo "unknown tls subcommand: $sub" >&2; usage >&2; exit 2 ;;
    esac
    ;;
  cert)
    sub="${1:-list}"; shift || true
    case "$sub" in
      list) api GET /api/certs | emit ;;
      link)
        DOMAIN="${1:-}"; shift || true
        CERT=""; KEY=""
        while [[ $# -gt 0 ]]; do
          case "$1" in
            --cert) CERT="${2:-}"; shift 2 ;;
            --key) KEY="${2:-}"; shift 2 ;;
            *) echo "unknown option: $1" >&2; exit 2 ;;
          esac
        done
        [[ -n "$DOMAIN" && -n "$CERT" && -n "$KEY" ]] || { echo "usage: cert link <domain> --cert PATH --key PATH" >&2; exit 2; }
        BODY="$(python3 -c 'import json,sys; print(json.dumps({"domain":sys.argv[1],"sourceCertPath":sys.argv[2],"sourceKeyPath":sys.argv[3]}))' "$DOMAIN" "$CERT" "$KEY")"
        api POST /api/certs/local-sync "$BODY" | emit ;;
      self-signed)
        [[ $# -ge 1 ]] || { echo "usage: cert self-signed <domain>" >&2; exit 2; }
        api POST /api/certs/self-signed "{\"domain\":\"$1\"}" | emit ;;
      apply)
        DOMAIN="${1:-}"; shift || true
        PREFIX=""; PANEL="true"
        while [[ $# -gt 0 ]]; do
          case "$1" in
            --prefix) PREFIX="${2:-}"; shift 2 ;;
            --no-panel) PANEL="false"; shift ;;
            *) echo "unknown option: $1" >&2; exit 2 ;;
          esac
        done
        [[ -n "$DOMAIN" ]] || { echo "usage: cert apply <domain> [--prefix sub] [--no-panel]" >&2; exit 2; }
        api POST "/api/certs/${DOMAIN}/apply" "{\"prefix\":\"${PREFIX}\",\"panel\":${PANEL}}" | emit ;;
      unapply) api POST /api/certs/unapply '{}' | emit ;;
      renew)
        [[ $# -ge 1 ]] || { echo "usage: cert renew <domain>" >&2; exit 2; }
        api POST "/api/certs/$1/renew" '{}' | emit ;;
      delete)
        [[ $# -ge 1 ]] || { echo "usage: cert delete <domain>" >&2; exit 2; }
        api DELETE "/api/certs/$1" | emit ;;
      *) echo "unknown cert subcommand: $sub" >&2; usage >&2; exit 2 ;;
    esac
    ;;
  inbound)
    sub="${1:-list}"; shift || true
    case "$sub" in
      list) api GET /api/inbounds | emit ;;
      toggle)
        [[ $# -ge 1 ]] || { echo "usage: inbound toggle <id>" >&2; exit 2; }
        api POST "/api/inbounds/$1/toggle" '{}' | emit ;;
      delete)
        [[ $# -ge 1 ]] || { echo "usage: inbound delete <id>" >&2; exit 2; }
        api DELETE "/api/inbounds/$1" | emit ;;
      export)
        [[ $# -ge 1 ]] || { echo "usage: inbound export <id>" >&2; exit 2; }
        api GET "/api/inbounds/$1/export" | emit ;;
      *) echo "unknown inbound subcommand: $sub" >&2; usage >&2; exit 2 ;;
    esac
    ;;
  settings)
    sub="${1:-get}"
    case "$sub" in
      get) api GET /api/settings | emit ;;
      *) echo "usage: settings get" >&2; exit 2 ;;
    esac
    ;;
  bbr)
    sub="${1:-on}"
    case "$sub" in
      on|enable) api POST /api/system/bbr '{}' | emit ;;
      off|disable|stop) api DELETE /api/system/bbr | emit ;;
      *) echo "usage / 用法: bbr [on|off]" >&2; exit 2 ;;
    esac
    ;;
  reset-secret)
    NEW_SECRET="${1:-$(tr -dc 'A-Za-z0-9' </dev/urandom | head -c 20)}"
    if grep -q '^CONCORD_WEB_SECRET=' "$ENV_FILE" 2>/dev/null; then
      sed -i "s|^CONCORD_WEB_SECRET=.*|CONCORD_WEB_SECRET=${NEW_SECRET}|" "$ENV_FILE"
    else
      mkdir -p "${DATA_DIR}/state"
      printf '%s\n' "$NEW_SECRET" > "${DATA_DIR}/state/web_secret"
      chmod 600 "${DATA_DIR}/state/web_secret"
    fi
    systemctl restart "$SERVICE_NAME"
    if [[ "$JSON" -eq 1 ]]; then
      python3 -c 'import json,sys; print(json.dumps({"ok":True,"secret":sys.argv[1]}))' "$NEW_SECRET"
    else
      echo "New Panel Secret / 新登录密码: ${NEW_SECRET}"
    fi
    ;;
  upgrade-core)
    TARGET_VER="${1:-latest}"
    api POST /api/core/upgrade "{\"version\":\"${TARGET_VER}\"}" | emit ;;
  upgrade)
    curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | bash ;;
  uninstall)
    exec /usr/local/bin/concord-server-uninstall "$@" ;;
  help|-h|--help) usage ;;
  *) echo "unknown command: $cmd" >&2; usage >&2; exit 2 ;;
esac
