<div align="center">
  <img src="docs/logo.svg" alt="concord-server" width="460" />

  <p><strong>A lightweight, ready-to-run personal proxy server &amp; Web panel</strong></p>
  <p>All-Rust stack (<a href="https://github.com/concord-net/concord">Concord</a> core + standalone panel) · <strong>~25 MiB</strong> idle RAM · Built for 512MB VPSes</p>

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

  <br />
  <img src="docs/screenshots/dashboard-en.png" alt="Concord Server Dashboard" width="960" />
</div>

---

## Up and Running in One Command

Zero Docker, zero prompts, no tedious setup. One command gives you a ready-to-use proxy server and a clean Web panel:

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --acme
```

On a fresh install, everything is configured automatically:

- **Ready to connect**: Pre-creates 6 popular nodes (`VLESS Reality`, `Hysteria2`, `TUIC v5`, `AnyTLS`, `Shadowsocks 2022`, `NaiveProxy`)*
- **Tuned by default**: Enables BBR + fq and safe QUIC UDP buffer tuning automatically
- **Secure out of the box**: Random secret URL path, 20-character password, automatic host firewall rules, and native HTTPS
- **Works with or without a domain**: With `--acme`, the installer installs `acme.sh` & `socat`, opens host firewall TCP `80` automatically, and tries to issue a free **Let's Encrypt short-lived IP certificate** on fresh installs (trusted browser lock + encrypted online subscriptions); otherwise it smoothly falls back to self-signed HTTPS

> \* If the current Concord core release does not yet support a protocol (e.g., NaiveProxy), it is created disabled so all other nodes run smoothly—just update the core from the panel later and toggle it on.
>
> **Cloud Firewall Note**: `install.sh` configures host `ufw` / `firewalld` / `iptables` automatically. On Oracle OCI, AWS, Aliyun, or Tencent Cloud, also allow the panel port (default TCP `2053`), your node ports, and TCP `80` (for free IP certificates) in your cloud Security List / Security Group.

Customize port, path, and password (add `--swap` on 512MB VPSes):

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --port 2053 --path /my-panel --secret "your-strong-password" --swap --acme
```

Re-run the same command anytime to upgrade seamlessly—your port, path, password, nodes, and certificates are preserved.

---

## Why Concord Server?

Most proxy panels are built for multi-tenant billing and feel heavy on a small VPS. **Concord Server** keeps the familiar personal workflow of 3x-ui, cuts out the bloat, and runs both control plane and proxy core in Rust.

| Comparison | 3x-ui + Xray / sing-box | **Concord Server** |
| --- | --- | --- |
| Idle RAM (ARM64 Ubuntu 24.04) | ~90 – 180 MiB | **~25 MiB** |
| Stack | Go + Go | **Rust + Rust (no GC pauses)** |
| Distro Compatibility | Depends on host glibc | Runs natively on Debian 11–13 / Ubuntu 20–24 / Alpine / Rocky |
| Upgrades | Often requires full upgrade or image pull | **Decoupled panel & core upgrades with automatic rollback** |
| Backups | SQLite database | Lightweight JSON, one-click export & restore |

---

## Highlights

- **All Major Protocols, Ready Out of the Box**: VLESS + Reality (Vision / XHTTP / WS / gRPC), Hysteria2 (obfs / masquerade / UDP port hopping), TUIC v5, AnyTLS, Trojan, Shadowsocks 2022 (+ ShadowTLS v3), VMess, and NaiveProxy—with optional paired IPv6 nodes.
- **Automatic Firewall & BBR Tuning**: Opening/enabling nodes automatically syncs host firewall and UDP port-hopping rules; built-in one-click BBR + QUIC toggle with live status.
- **Multi-Cert Storage & One-Click Apply**: Keep multiple certificates side by side without overwriting older ones. Click **Apply** on any certificate to switch panel HTTPS, subscription domain, and all TLS nodes together, with automatic hot-reload after renewal.
- **Worry-Free Auto-Updates**: Panel auto-update is enabled by default on native installs; Concord core updates independently with SHA256 verification and automatic rollback if preflight checks fail.
- **Clean Outbound Routing**: Blocks private/loopback ranges (SSRF guard) and SMTP ports (25/465/587) by default, and optionally routes selected domains through an upstream SOCKS5/HTTP proxy (e.g., local Cloudflare WARP).
- **Effortless Client Import**: Local SVG QR codes, share URIs, YAML snippets, and `/sub/<token>` subscriptions for [`concord-client`](https://github.com/LastNever/concord-client), FlClash, Mihomo, v2rayN, and Shadowrocket. Without a domain or port `80`, export YAML or copy all URIs directly—or opt in to same-port HTTP subscription fallback (`/sub/` only; panel login & API remain HTTPS).

---

## Screenshots

| Inbound Nodes (Presets · QR · Auto Firewall) | Multi-Cert Management (IP / Domain / Local Sync · One-Click Apply) |
| :---: | :---: |
| <img src="docs/screenshots/inbounds-en.png" alt="Inbound Nodes Management" /> | <img src="docs/screenshots/certs-en.png" alt="Certificates Management" /> |

---

## Switch Certificates in One Click (No Reinstall)

Pick the certificate that matches your setup and hit **Apply**—panel HTTPS and TLS nodes switch together:

| Your Setup | Recommended Certificate | How to Switch |
| --- | --- | --- |
| **No domain · TCP 80 open (Recommended)** | Let's Encrypt IP Certificate | Auto-attempted with `--acme`, or run `concord-server tls ip` (trusted green lock + encrypted HTTPS subscriptions, auto-renews ~6-day cert) |
| **No domain · TCP 80 blocked** | Self-Signed (Default Fallback) | Ready on install; import via YAML download / copy URIs, or enable HTTP subscription fallback |
| **Existing cert / wildcard cert** | Local Directory Sync | Link an existing cert directory (e.g., 1Panel / Nginx, auto-synced when renewed externally) and click Apply |
| **Domain · Issue a new cert** | ACME Domain Certificate | `concord-server tls acme your.domain.com` (HTTP-01 or DNS-01 auto-renewal) |

---

## Everyday CLI

Manage services, certificates, and nodes anytime without reinstalling (most commands support `--json`):

```bash
concord-server info           # Panel URL, cert status & login secret
concord-server doctor         # Health check for service, panel & core
concord-server tls ip         # Issue & apply free Let's Encrypt IP cert
concord-server tls acme NAME  # Issue & apply domain cert with auto-renewal
concord-server cert list      # List managed certificates
concord-server inbound list   # List inbound nodes
concord-server reset-secret   # Rotate panel password
concord-server upgrade-core   # Upgrade Concord core in place
concord-server upgrade        # Upgrade panel
concord-server logs           # Tail live logs
concord-server uninstall      # Uninstall (keeps data; pass --purge to wipe everything)
```

### Uninstall

Choose **one** of the two commands below (uninstalling removes the `concord-server` CLI itself; pass `--purge` directly if you want to remove data too):

```bash
# Remove binaries & systemd unit (preserves /var/lib/concord-server data & certificates)
sudo concord-server uninstall

# Or: completely remove binaries, config, node data, certificates & sysctl tuning
sudo concord-server uninstall --purge
```

Or run the uninstall script directly if the CLI helper is not present:

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/uninstall.sh | \
  sudo bash -s -- --purge
```

---

<details>
<summary><strong>Full Install Flags &amp; Docker Deployment</strong></summary>

### Installer Options

| Flag | Description | Default |
| --- | --- | --- |
| `--port <PORT>` | Panel listening port (auto-picks a free port if occupied on fresh install) | `2053` |
| `--bind <IP>` | Panel bind address | `0.0.0.0` |
| `--path <PATH>` | Custom secret URL prefix (e.g., `/my-panel`) | Random 10-char path |
| `--no-path` | Serve panel at `/` | Off |
| `--secret <SECRET>` | Custom login password | Random 20-char secret |
| `--data-dir <DIR>` | Persistent data, certs & core directory | `/var/lib/concord-server` |
| `--bbr` / `--no-bbr` | Enable / skip BBR + fq + QUIC UDP buffer tuning | On |
| `--swap` | Create a 512MB `/swapfile` when no swap exists | Off |
| `--acme` | Install `acme.sh` & `socat` and open host firewall TCP `80` (auto-tries free IP cert on fresh install) | Off |
| `--tls <MODE>` | Panel HTTPS: `self-signed`, `file`, or `cert` | `self-signed` (preserved on upgrade) |
| `--tls-domain <DOMAIN>` | Optional domain for self-signed cert | None |
| `--tls-cert <PATH>` / `--tls-key <PATH>` | PEM paths for `--tls file` | None |
| `--protocols <LIST>` | Initial nodes (e.g., `vless,hysteria2,tuic,anytls,shadowsocks,naive` or `none`) | All 6 defaults |
| `--enable-ipv6` / `--no-ipv6` | Also create paired IPv6 nodes for initial protocols | `--no-ipv6` |
| `--version <TAG>` | Release tag to install | `latest` |
| `--proxy <URL>` | Download proxy URL | None |
| `--mirror <URL>` | GitHub download mirror prefix | None |

### Docker (Optional)

Multi-arch image (`linux/amd64`, `linux/arm64`):

```bash
curl -fsSLO https://raw.githubusercontent.com/LastNever/concord-server/main/docker-compose.yml
# Edit CONCORD_SERVER_PATH and CONCORD_WEB_SECRET in docker-compose.yml
docker compose up -d
```

Image: `ghcr.io/lastnever/concord-server:latest`. The Concord core persists under `./data/bin/` so you can update it directly from the panel without pulling a new image.

</details>

---

## Links

- [LINUX DO](https://linux.do) — a community for tech enthusiasts

---

## License

Released under the [GNU General Public License v3.0](LICENSE).
