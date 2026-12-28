<div align="center">
  <img src="docs/logo.svg" alt="concord-server" width="460" />

  <p><strong>Ultra-Lightweight Full-Stack Rust Personal Proxy Server &amp; Panel — Engineered for 512MB VPSes</strong></p>
  <p>Powered by <a href="https://github.com/concord-net/concord">concord-net/concord</a> (musl + low-RSS jemalloc) · Static Rust Control Plane <code>concord-serverd</code> · Modern Embedded Web UI</p>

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

## Why Concord Server?

Traditional multi-tenant panels (like 3x-ui) run two Go runtimes plus SQLite, often consuming 100–200 MiB RAM at idle and risking OOM on **512MB VPSes** (BandwagonHost Minibox, RackNerd, Oracle micro instances).

**Concord Server** is purpose-built for **personal self-hosting** with a **100% Rust data + control stack**:
- **~22–35 MiB total idle RSS** (`concord-serverd` static musl binary + `concord-net/concord` musl core with low-RSS jemalloc).
- **Zero-glibc native installs**: Release bundles ship a tiny self-contained musl runtime (~2.5 MB), running natively on Debian 11/12/13, Ubuntu 20.04–24.04, Alpine, Rocky, and AlmaLinux without Docker RAM overhead.
- **Full 3x-ui-class feature set**: VLESS Reality (Vision / XHTTP / WS / gRPC), Hysteria2 (+ port hopping + masquerade), TUIC v5, AnyTLS, Trojan, Shadowsocks 2022 (+ ShadowTLS v3), VMess, NaiveProxy, in-browser SVG QR codes, Clash/Concord YAML subscriptions, ACME HTTP-01/DNS-01 auto-renewal, BBR + QUIC sysctl tuning, firewall port audit, and outbound SSRF/SMTP protection.

---

## One-Click Native Install (Recommended for 512MB VPS)

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --bbr --swap --acme
```

### Loopback-Only Hardened Mode (SSH Tunnel Access Only)

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --bind 127.0.0.1 --port 2053 --bbr --swap --acme
```

Then access securely via SSH port forwarding:
```bash
ssh -N -L 2053:127.0.0.1:2053 root@<YOUR_VPS_IP>
```

---

## CLI Management Helper

```bash
concord-server info            # Show panel URL, secret path, password & status
concord-server status          # Systemd status & memory usage
concord-server restart         # Restart service
concord-server logs            # Tail live journal logs
concord-server reset-secret    # Rotate panel secret
concord-server upgrade         # In-place upgrade preserving config & certs
concord-server uninstall       # Remove binaries (--purge deletes data too)
```

---

## Docker Deployment (Optional, for Hosts with ≥ 1GB RAM)

```bash
curl -fsSLO https://raw.githubusercontent.com/LastNever/concord-server/main/docker-compose.yml
# Edit CONCORD_SERVER_PATH and CONCORD_WEB_SECRET
docker compose up -d
```

---

## License

Released under the [GNU General Public License v3.0](LICENSE).
