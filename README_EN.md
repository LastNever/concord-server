<div align="center">
  <img src="docs/logo.svg" alt="concord-server" width="460" />

  <p><strong>Lightweight Personal Rust Proxy Server &amp; Web Panel Powered by Concord</strong></p>
  <p><a href="https://github.com/concord-net/concord">concord-net/concord</a> (musl + jemalloc) · Static Rust Control Plane <code>concord-serverd</code> · Embedded Web UI</p>

  <p>
    <a href="https://github.com/LastNever/concord-server/actions/workflows/ci.yml">
      <img src="https://github.com/LastNever/concord-server/actions/workflows/ci.yml/badge.svg" alt="CI" />
    </a>
    <a href="https://github.com/LastNever/concord-server/actions/workflows/release.yml">
      <img src="https://github.com/LastNever/concord-server/actions/workflows/release.yml/badge.svg" alt="Release" />
    </a>
    <a href="https://github.com/LastNever/concord-server/pkgs/container/concord-server">
      <img src="https://img.shields.io/badge/GHCR-ghcr.io%2Flastnever%2Fconcord--server-4F6BED?logo=github" alt="GHCR" />
    </a>
    <img src="https://img.shields.io/badge/Arch-amd64%20%7C%20arm64-10B981" alt="Multi-Arch" />
    <img src="https://img.shields.io/badge/Idle%20RAM-~25%20MiB-10B981" alt="Idle RAM" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-GPL--3.0-blue.svg" alt="License GPL-3.0" />
    </a>
  </p>

  <p>
    <a href="README.md">简体中文</a> · <strong>English</strong> · Companion Client: <a href="https://github.com/LastNever/concord-client">concord-client</a>
  </p>
</div>

---

## One-Click Install (Linux systemd, Recommended)

Listens on `0.0.0.0:2053` by default with native self-signed HTTPS, BBR + QUIC tuning enabled, an auto-generated secret URL path and 20-character password, automatic host firewall rules, and 6 pre-created nodes (`vless` Reality, `hysteria2`, `tuic` v5, `anytls`, `shadowsocks` 2022, `naive` Proxy):

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --acme
```

Customize port, secret path, and password (add `--swap` on 512MB VPSes):

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --port 2053 --path /my-panel --secret "your-strong-password" --bbr --swap --acme
```

> **Cloud Firewall Note**: `install.sh` automatically configures host `ufw` / `firewalld` / `iptables`. If hosted on Oracle OCI, AWS, Aliyun, or Tencent Cloud, also allow TCP `2053` (and your inbound ports) in your cloud Security List / Security Group. Pass `--bind 127.0.0.1` if you prefer reverse-proxy or SSH-tunnel-only access.

---

## Features

- **Low Memory Footprint (~25 MiB Idle RSS)**: Full Rust stack (`concord-serverd` ~3.5 MiB + `concord-core` musl/jemalloc ~21.5 MiB) with a self-contained musl runtime that runs natively on Debian 11–13, Ubuntu 20.04–24.04, Alpine, and Rocky without glibc conflicts.
- **Inbound Protocols & Paired IPv6**: VLESS + Reality (Vision / XHTTP / WS / gRPC), Hysteria2 (+ obfs + masquerade + UDP port hopping), TUIC v5, AnyTLS, Trojan, Shadowsocks 2022 (+ ShadowTLS v3), VMess, NaiveProxy. One-click install interactively lets you pick initial protocols and a single global IPv6 toggle (or add later in UI); creating an inbound in the UI can also spawn a paired same-protocol IPv6 inbound.
- **Automatic Host Firewall Sync**: Opens TCP/UDP ports (and UDP port-hopping NAT rules) automatically when adding/enabling an inbound, closes unused ports on delete/disable, and reminds you to sync cloud security groups.
- **TLS Certificates & One-Click Domain Apply**: Separate Existing/Add tabs supporting local host directory sync (no redundant ACME auto-renew), ACME DNS-01/HTTP-01 auto-renewal, self-signed, and manual PEM. One-click Apply fills and locks the domain (with subdomain prefix prompt for wildcard certs) across panel settings, subscriptions, and all TLS inbounds.
- **Decoupled Auto-Updates**: Panel auto-update is enabled by default on native systemd installs (SHA256 verified), and persisted Concord core in `<data_dir>/bin/` supports optional scheduled auto-updates or one-click upgrades with `concord -t` preflight and rollback.
- **Subscriptions & QR Codes**: Local SVG QR codes, standard share URIs, Clash/Concord YAML snippets, and `/sub/<token>` endpoints.

---

## CLI Helper

```bash
concord-server info            # Panel URL, secret path, password & status
concord-server status          # Service status & memory usage
concord-server restart         # Restart service
concord-server logs            # Tail live journal logs
concord-server reset-secret    # Rotate panel password
concord-server upgrade-core    # Upgrade persisted Concord core (SHA256 verified)
concord-server upgrade         # Upgrade panel & runtime
concord-server uninstall       # Remove binaries (--purge removes data too)
```

---

## Docker (Optional)

```bash
curl -fsSLO https://raw.githubusercontent.com/LastNever/concord-server/main/docker-compose.yml
docker compose up -d
```

Image: `ghcr.io/lastnever/concord-server:latest` (`linux/amd64`, `linux/arm64`).

---

## License

[GNU General Public License v3.0](LICENSE)
