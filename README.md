<div align="center">
  <img src="docs/logo.svg" alt="concord-server" width="460" />

  <p><strong>基于 Concord 的轻量级个人 Rust 代理服务端与 Web 管理面板</strong></p>
  <p>Rust 代理核心 <a href="https://github.com/concord-net/concord">concord-net/concord</a> (musl + jemalloc) · Rust 单二进制控制面 <code>concord-serverd</code> · 现代 Web UI</p>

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
    <strong>简体中文</strong> · <a href="README_EN.md">English</a> · 配套客户端：<a href="https://github.com/LastNever/concord-client">concord-client</a>
  </p>
</div>

---

## 一键安装（Linux systemd，推荐）

**一条命令装好就能用，不提问、不配置。** 默认开启 BBR + QUIC 调优、默认自签 HTTPS（无域名也能加密访问）、随机隐藏路径、20 位随机密码、自动放行防火墙，并默认预创建 6 个常用节点（VLESS Reality / Hysteria2 / TUIC v5 / AnyTLS / Shadowsocks 2022 / NaiveProxy）；装完直接打印面板链接和下一步指引。详细配置之后在 Web 面板或 CLI 里改，不用重装：


```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --acme
```

自定义端口、隐藏路径与密码（512MB 小内存机器可额外加 `--swap` 自动补 512MB Swap）：

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --port 2053 --path /my-panel --secret "your-strong-password" --bbr --swap --acme
```

> **云主机提示**：安装脚本会自动配置本机 `ufw` / `firewalld` / `iptables`；如果你使用的是 **甲骨文 OCI、阿里云、腾讯云、AWS** 等云服务商，请在云控制台的安全列表 / 安全组中同步放行面板端口（默认 `TCP 2053`）及后续创建的节点端口。
> 如希望面板完全不暴露公网、仅走反代或 SSH 隧道，可在安装时加 `--bind 127.0.0.1`。

### 面板 HTTPS 四种模式（装完随时切换，不用重装）

| 模式 | 场景 | 怎么开 |
| --- | --- | --- |
| **A 自签**（默认） | 没有域名，IP 直连 | 装好就是，浏览器警告一次 |
| **B 已有证书** | 1Panel/Nginx 已有正式证书、泛域名证书 | `concord-server cert link 域名 --cert /path/fullchain.pem --key /path/privkey.pem` 后 `cert apply 域名` |
| **C 新申请** | 有域名、小机器（如搬瓦工） | `concord-server tls acme 你的域名`（默认 HTTP-01 自动续签；`--dns cloudflare --dns-env CF_Token=...` 走 DNS-01） |
| **D 反代** | 已有 1Panel/Nginx/Caddy 反代面板 | `concord-server tls off`（节点证书不受影响，照常一键应用） |

一键应用证书默认同时切换面板 HTTPS；证书续期/同步后面板 60 秒内热重载，不重启、不断连。
反代只代理面板与订阅的 HTTP，节点（Hysteria2/TUIC 等 UDP、Trojan/VLESS 等 TCP+TLS）由核心直接终止 TLS，与反代无关。

### CLI（人 + AI 都能用）

```bash
concord-server info --json        # 面板地址/模式/证书到期/节点数
concord-server doctor --json      # 自检
concord-server tls status         # 面板 HTTPS 当前模式
concord-server cert list          # 证书列表
concord-server inbound list       # 节点列表
concord-server help               # 全部命令（多数支持 --json，退出码明确）
```

---

## 简介与资源对比

`concord-server` 面向个人自用场景，参考 3x-ui 的常用工作流，但去除了多租户计费等冗余模块，控制面与代理核心全部使用 Rust 编写。在 ARM64 Ubuntu 24.04 实测空闲常驻内存仅约 **25 MiB**（面板 `3.5 MiB` + Concord 核心 `21.5 MiB`），在 512MB 内存的轻量 VPS 上也能轻松长期运行。

| 对比项 | 3x-ui + Xray / sing-box | **Concord Server** |
| --- | --- | --- |
| 控制面 / 核心 | Go + Go | **Rust + Rust（无 GC 停顿）** |
| 实测空闲内存 (RSS) | ~90 – 180 MiB | **~25 MiB** (`musl + jemalloc`) |
| 状态存储 | SQLite | 原子 JSON 文件（支持一键备份/恢复） |
| 发行版兼容 | 视宿主机 glibc 而定 | 自包含 musl 运行时（Debian 11–13 / Ubuntu 20–24 / Alpine / Rocky 通用） |
| 核心升级 | 通常需更新整套面板或重拉镜像 | **核心持久化在 `data/bin/`，支持面板内定时自动更新或手动 SHA256 校验热升级** |

---

## 主要功能

- **多协议入站与 IPv6 双节点**：支持 **VLESS + Reality (Vision / XHTTP / WS / gRPC)**、**Hysteria2 (QUIC / Obfs / Masquerade / 端口跳跃)**、**TUIC v5**、**AnyTLS**、**Trojan**、**Shadowsocks 2022 (+ ShadowTLS v3)**、**VMess**、**NaiveProxy**。一键安装时可直接交互选择初始化协议与是否统一启用 IPv6（或稍后在面板添加）；面板新增节点也支持勾选同时创建同协议 IPv6 节点。
- **自动防火墙管理**：添加/启用节点时自动在宿主机防火墙（`ufw` / `firewalld` / `iptables`）放行对应 TCP/UDP 端口及 UDP 端口跳跃 NAT 规则；删除/停用节点时自动关闭不再被占用的端口，并提醒同步调整上游云平台安全组。
- **TLS 证书管理与一键应用**：
  - 分为「已有证书」与「添加证书」双标签：支持关联本机已有证书目录（1Panel / Nginx / Caddy / Certbot，仅后台同步文件，不执行自动续期）、ACME DNS-01 / HTTP-01 自动续期、ECDSA 自签与手动导入。
  - 支持**一键应用证书域名**：自动填入面板公网域名、订阅链接及所有需要证书的节点（泛域名证书可指定子域名前缀），并锁定各处域名避免误改。
- **核心与面板解耦 & 自动更新**：
  - 原生 systemd 部署**默认开启面板自动更新**（SHA256 校验 + 自动重启），可在设置页随时开关或调整周期。
  - Concord 核心持久化在 `<data_dir>/bin/`，支持开启核心后台自动更新或手动一键热升级（SHA256 校验 + `concord -t` 预检 + 启动失败自动回滚）。
- **网络加速与出口规则**：
  - 支持一键启用 **TCP BBR + fq + QUIC UDP 缓冲区调优**（按内存自动设定安全上限）。
  - 支持默认屏蔽私网回环（防 SSRF）与 SMTP 发信端口（25/465/587），并可配置上游 SOCKS5/HTTP 代理（如本机 Cloudflare WARP）按域名分流。
- **客户端分享与订阅**：
  - 单节点提供本地生成的 SVG 二维码、标准分享 URI 和 Clash / Concord YAML 片段。
  - 提供独立订阅地址 `/sub/<随机Token>`，可直接导入 [`concord-client`](https://github.com/LastNever/concord-client) / FlClash / Mihomo（默认 YAML）或 v2rayN / Shadowrocket（`?format=uri`）。

---

## 系统架构

```mermaid
flowchart LR
    Admin["浏览器 Web UI"] -->|HTTP / HTTPS :2053<br/>隐藏路径 + 密码登录| Panel["concord-serverd (~3.5 MiB)<br/>静态 Rust 控制面"]
    Client["concord-client / FlClash / 手机"] -->|VLESS Reality / Hy2 / TUIC<br/>AnyTLS / SS-2022 / Trojan| Core["concord-core (~21.5 MiB)<br/>musl + jemalloc"]
    Client -.->|GET /sub/&lt;token&gt;| Panel

    subgraph Host["Linux VPS (systemd 或 Docker)"]
        Panel -->|embedded SPA| UI["React Web UI"]
        Panel -->|"concord -t 预检<br/>REST 热重载"| Core
        Panel -->|"ACME 续签 / 本机目录同步"| Certs[("data/concord/certs/")]
        Core --- Certs
        Panel <--> Bin[("data/bin/<br/>持久化核心")]
        Panel <--> State[("data/state/store.json")]
    end
```

---

## 安装参数与常用 CLI

### 安装脚本参数

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `--port <PORT>` | 面板监听端口 | `2053` |
| `--bind <IP>` | 面板监听地址（公网可直达用 `0.0.0.0`，仅反代/隧道用 `127.0.0.1`） | `0.0.0.0` |
| `--path <PATH>` | 自定义面板访问路径（如 `/my-panel`） | 首次安装自动生成 10 位随机路径 |
| `--no-path` | 使用根路径 `/` | 关闭 |
| `--secret <SECRET>` | 自定义面板登录密码 | 自动生成 20 位随机密码 |
| `--data-dir <DIR>` | 数据、证书与持久化核心目录 | `/var/lib/concord-server` |
| `--bbr` / `--no-bbr` | 开启 / 跳过 BBR + fq + QUIC UDP 缓冲区调优 | 默认开启 |
| `--swap` | 无 Swap 时自动创建 512MB `/swapfile` | 关闭 |
| `--tls <MODE>` | 面板原生 HTTPS：`self-signed`（自动生成自签证书）、`file`（自备证书）、`off`（明文 HTTP，走反代时用） | 首次安装 `self-signed`，升级保留原设置 |
| `--tls-domain <DOMAIN>` | 自签证书域名（可选，没有域名用 IP 访问也可以） | 无 |
| `--tls-cert <PATH>` / `--tls-key <PATH>` | `--tls file` 时的证书/私钥 PEM 路径 | 无 |
| `--acme` | 安装 `acme.sh` 用于 ACME 证书申请与续签 | 关闭 |
| `--protocols <LIST>` | 预创建节点协议（逗号分隔，如 `vless,hysteria2,tuic,anytls,shadowsocks,naive` 或 `none`） | 首次安装默认创建上述 6 个节点 |
| `--enable-ipv6` | 为预创建协议统一额外创建同协议 IPv6 节点 | 首次安装交互询问一次 |
| `--non-interactive` | 跳过交互提示，适合自动化脚本 | 关闭 |
| `--proxy <URL>` | 安装过程使用的下载代理 | 无 |
| `--mirror <URL>` | GitHub 下载镜像前缀 | 无 |

重复执行安装脚本即可平滑升级，自动保留已有端口、路径、密码、节点和证书。

> **面板 HTTPS**：面板原生支持 TLS，不需要为了 HTTPS 额外跑反向代理（小内存 VPS 友好）。首次安装默认自签 HTTPS（浏览器会警告一次）；有域名可用 `--tls-domain example.com` 让自签证书带域名，或用 `--tls file --tls-cert fullchain.pem --tls-key privkey.pem` 挂正式证书。已有反代的机器用 `--tls off` 保持明文 HTTP。

### 命令行管理 `concord-server`

```bash
concord-server info            # 查看面板地址、安全路径、登录密码与运行状态
concord-server status          # 查看 systemd 状态与内存占用
concord-server restart         # 重启服务
concord-server logs            # 查看实时日志
concord-server reset-secret    # 重置面板密码
concord-server upgrade-core    # 仅原地升级持久化目录中的 Concord 核心
concord-server upgrade         # 升级面板与运行时
concord-server uninstall       # 卸载程序（加 --purge 同时清除数据）
```

---

## Docker 部署（可选）

适合已有 Docker 环境的服务器（基于 `alpine:3.21`，多架构 `linux/amd64` & `linux/arm64`）：

```bash
curl -fsSLO https://raw.githubusercontent.com/LastNever/concord-server/main/docker-compose.yml
# 修改 docker-compose.yml 中的 CONCORD_SERVER_PATH 与 CONCORD_WEB_SECRET
docker compose up -d
```

镜像地址：`ghcr.io/lastnever/concord-server:latest`（Concord 核心持久化在挂载卷 `./data/bin/` 中，后续直接在面板内即可在线更新核心，无需重拉镜像）。

---

## 许可证

基于 [GNU General Public License v3.0](LICENSE) 开源发布。
