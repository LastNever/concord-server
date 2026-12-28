<div align="center">
  <img src="docs/logo.svg" alt="concord-server" width="460" />

  <p><strong>专为个人自用与 512MB 小内存 VPS 打造的全栈 Rust 轻量级代理服务端面板</strong></p>
  <p>Rust 代理核心 <a href="https://github.com/concord-net/concord">concord-net/concord</a> (musl + jemalloc 低驻留) · Rust 单二进制控制面 <code>concord-serverd</code> · 现代 Web UI</p>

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
    <a href="https://github.com/concord-net/concord/releases">
      <img src="https://img.shields.io/github/v/release/concord-net/concord?label=Concord%20Core&color=F97316" alt="Concord Core" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-GPL--3.0-blue.svg" alt="License GPL-3.0" />
    </a>
  </p>

  <p>
    <strong>简体中文</strong> · <a href="README_EN.md">English</a> · 配套无头客户端：<a href="https://github.com/LastNever/concord-client">concord-client</a>
  </p>
</div>

---

## 为什么选择 Concord Server？

传统的 3x-ui / s-ui 面向多租户运营，通常会同时运行 Go 面板 + SQLite + Go 代理核心（Xray / sing-box），在 **512MB 内存的小鸡 VPS**（如搬瓦工 Minibox、RackNerd、甲骨文微实例）上，光空闲常驻内存与 GC 尖峰就可能吃掉 120–250 MiB，容易触发 OOM 或拖慢网络转发。

**Concord Server** 专为**个人自用**重新设计：砍掉多租户计费冗余，保留你每天真正需要的功能，采用**全栈 Rust** 将内存压到极致：

| 对比维度 | 传统面板 (3x-ui + Xray / sing-box) | **Concord Server (全栈 Rust)** |
| --- | --- | --- |
| **控制面 + 核心语言** | Go + Go（双 GC 运行时） | **Rust + Rust（零 GC 停顿）** |
| **空闲常驻内存 (RSS)** | ~90 – 180 MiB | **~22 – 35 MiB** (`musl + jemalloc` 低驻留) |
| **数据存储** | SQLite + WAL 线程 | 原子 JSON 状态文件（零额外线程，秒级备份） |
| **512MB VPS 友好度** | 需谨慎控内存，易触发 OOM | **原生 systemd 零 Docker + 内存护航 (`MemoryHigh=180M`)** |
| **Linux 发行版兼容** | 依赖宿主机 glibc | **内置自包含 musl 运行时，Debian 11/12/13、Ubuntu 20–24、Alpine、Rocky 全通吃** |
| **生态协同** | 需手动转换客户端配置 | **原生直出 Concord / FlClash / Mihomo 一键订阅 YAML + 通用 URI / 二维码** |

---

## 核心特性

- **全栈 Rust · 极致低占用**：
  - **代理核心**：官方 [`concord-net/concord`](https://github.com/concord-net/concord) `linux-musl` 构建，默认注入低驻留 jemalloc 参数（`narenas:1,dirty_decay_ms:0,muzzy_decay_ms:0,tcache:false`），配置重载后立即归还物理内存。
  - **面板与核心解耦 · 持久化在线升级**：Concord 核心二进制独立持久化于数据目录 `<data_dir>/bin/` 中，无需重拉 Docker 镜像或重装面板，可直接在 Web UI **系统设置** 或 CLI (`concord-server upgrade-core`) 一键检测上游新版本、SHA256 校验、新核心 `concord -t` 预检并平滑替换（失败自动回滚）。
  - **控制面**：静态链接 Rust 单二进制 `concord-serverd`（`axum 0.8` + 精简 2 线程 Tokio 运行时 + `rust-embed` 内嵌 React Web UI + 纯 Rust X25519 Reality 密钥生成 + 纯 Rust X.509 证书解析），无需安装 Python / Node / OpenSSL / 数据库。
- **主流抗封锁协议一站式管理**：
  - 一键模板创建 **VLESS + Reality (XTLS-Vision / XHTTP / WS / gRPC)**、**Hysteria2 (QUIC + Obfs + Masquerade + 端口跳跃)**、**TUIC v5**、**AnyTLS**、**Trojan**、**Shadowsocks 2022 (+ ShadowTLS v3)**、**VMess (支持 127.0.0.1 配合 Cloudflare Tunnel / Argo)**、**NaiveProxy**。
  - 每次变更自动执行 `concord -t` 预检，通过 Concord 内部 REST API 零中断热重载（自动回退 `SIGHUP`，校验失败自动回滚）。
- **内置 TLS 证书与 ACME 自动续期**：
  - 集成轻量纯 Shell 客户端 `acme.sh`，支持 **DNS-01 API**（Cloudflare / AliDNS / DNSPod，**无需开放 80 端口**）与 **HTTP-01 Standalone**，同时支持一键生成 **ECDSA 自签证书**与手动粘贴 PEM。
  - 严格遵循 Concord 安全规范：所有证书均以**真实文件（非符号链接）**原子写入 Concord home 目录，到期前 30 天后台自动续期并触发 Concord **零停机热更新证书**。
- **一键 BBR 加速、QUIC 调优与端口审计**：
  - 面板与安装脚本均内置 **BBR + FQ + QUIC UDP 缓冲区调优**（根据主机内存自动分级：512MB VPS 安全上限 `8 MiB`，防止大缓冲区引发 OOM）。
  - 支持 **Hysteria2 / TUIC UDP 端口跳跃** 一键生成并应用 `iptables/ip6tables` NAT REDIRECT 规则。
  - **最小暴露面防火墙审计**：自动列出当前监听端口并生成精准 `ufw` / `iptables` / `nftables` 放行命令，绝不盲目覆盖你现有的严格 DROP 防火墙策略。
- **为珍贵 VPS IP 设计的安全加固**：
  - 自动生成**隐藏安全路径**（如 `/a8Kx92PqLm`，访问根路径 `/` 直接返回 `404` 抗主动探测）。
  - 支持 `--bind 127.0.0.1` 纯本地回环模式（配合 SSH 隧道或 Tailscale 访问面板，公网零暴露）。
  - 登录接口内置防爆破 IP 速率限制（5 次失败锁定 15 分钟）+ HttpOnly HMAC 签名 Cookie。
  - 出口默认内置防滥用规则：屏蔽私网/回环地址（防 SSRF）与 SMTP 发信端口（25/465/587，防垃圾邮件封机），并支持一键串联本机 **Cloudflare WARP SOCKS5** 解锁 AI / 流媒体。
- **即拿即用的客户端导出**：
  - 单个节点支持 **纯前端 SVG 二维码**（不经过第三方接口）、标准分享链接与 Clash/Concord YAML 片段。
  - 内置**私人订阅地址** `/sub/<随机Token>`，支持直连导入 [`concord-client`](https://github.com/LastNever/concord-client) / FlClash / Mihomo（默认 YAML）或 v2rayN / Shadowrocket（`?format=uri`）。

---

## 系统架构

```mermaid
flowchart LR
    Admin["管理员浏览器<br/>(直连隐藏路径 或 SSH 隧道)"] -->|HTTP + WS :2053<br/>Secret Path + Cookie Auth| Panel["Rust 控制面<br/>concord-serverd (~8 MiB)"]
    Client["个人设备 / concord-client / FlClash"] -->|VLESS Reality / Hy2 / TUIC<br/>AnyTLS / SS-2022 / Trojan| Core["Concord Rust 核心<br/>concord-core (~18 MiB)<br/>musl + jemalloc low-RSS"]
    Client -.->|GET /sub/&lt;token&gt;| Panel

    subgraph VPS["512MB Linux VPS (systemd 原生零 Docker)"]
        Panel -->|embedded SPA| UI["React + Tailwind Web UI"]
        Panel -->|"concord -t 预检<br/>127.0.0.1 REST 热重载"| Core
        Panel -->|"ACME 自动续期<br/>原子写入真实 PEM 文件"| Certs[("concord/certs/<br/>Concord 自动监听热加载")]
        Core --- Certs
        Panel <--> State[("state/store.json<br/>原子持久化")]
    end
```

---

## 快速开始：一键部署（推荐 512MB VPS 原生 systemd）

> **为什么 512MB VPS 强烈推荐原生 systemd 而不是 Docker？**
> Docker 守护进程（`dockerd` + `containerd`）自身就要常驻 **80–120 MiB 内存**；原生安装直接省下这笔开销，且本项目的 Release 包已内置自包含 musl 运行时，可在 **Debian 11/12/13、Ubuntu 20.04–24.04、Alpine、Rocky、AlmaLinux** (`amd64` / `arm64`) 上直接运行。

### 1. 标准全套一键安装（含 BBR + 512MB Swap 兜底 + acme.sh）

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --bbr --swap --acme
```

### 2. 极致安全模式（面板仅监听 `127.0.0.1`，公网零暴露）

适合珍贵线路 VPS（如 CN2 GIA）配合严格入站防火墙使用：

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --bind 127.0.0.1 --port 2053 --bbr --swap --acme
```

安装完成后，在本地电脑执行 SSH 端口转发即可安全访问面板：

```bash
ssh -N -L 2053:127.0.0.1:2053 root@<你的VPS_IP>
# 然后浏览器打开安装结束时输出的 http://127.0.0.1:2053/<随机路径>
```

### 3. 安装脚本全部参数

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `--port <PORT>` | 面板监听端口 | `2053` |
| `--bind <IP>` | 面板监听地址（建议 `127.0.0.1` 或 `0.0.0.0`） | `0.0.0.0` |
| `--path <PATH>` | 自定义面板隐藏路径（如 `/my-panel`） | 首次安装自动生成 10 位随机路径 |
| `--no-path` | 使用根路径 `/`（不推荐公网直接暴露） | 关闭 |
| `--secret <SECRET>` | 自定义面板登录密钥 | 自动生成 20 位高强度随机密钥 |
| `--data-dir <DIR>` | 状态、配置与证书持久化目录 | `/var/lib/concord-server` |
| `--bbr` | 自动开启 BBR + FQ + QUIC UDP 缓冲区调优 | 关闭 |
| `--swap` | 若无 Swap 则自动创建 512MB `/swapfile` 防 OOM | 关闭 |
| `--acme` | 自动安装轻量 `acme.sh`（续期由 Rust 面板接管） | 关闭 |
| `--proxy <URL>` | 安装过程使用的下载代理 | 无 |
| `--mirror <URL>` | 可选 GitHub 镜像前缀 | 无 |

重复执行安装命令即可**平滑无损升级**（自动保留原端口、路径、密码、节点与证书）。

---

## 命令行工具 `concord-server`

安装后自动注册 `/usr/local/bin/concord-server` 快捷管理工具：

```bash
concord-server info            # 查看面板地址、安全路径、登录密钥与运行状态
concord-server status          # 查看 systemd 服务与内存占用
concord-server restart         # 重启服务
concord-server logs            # 实时追踪运行日志
concord-server reset-secret    # 重置/轮换面板密码
concord-server upgrade-core    # 仅原地升级持久化目录中的 Concord 核心（SHA256 校验）
concord-server upgrade         # 一键升级面板与运行时
concord-server uninstall       # 卸载程序（保留数据；加 --purge 彻底清除）
```

---

## Docker 部署（可选，适合内存 ≥ 1GB 的主机）

```bash
curl -fsSLO https://raw.githubusercontent.com/LastNever/concord-server/main/docker-compose.yml
# 编辑 docker-compose.yml 修改 CONCORD_SERVER_PATH 与 CONCORD_WEB_SECRET
docker compose up -d
```

镜像基于 `alpine:3.21` 构建，体积约 ~35 MiB，支持 `linux/amd64` 与 `linux/arm64`：
- `ghcr.io/lastnever/concord-server:latest`

---

## 支持的入站协议一览

| 协议 | 特点与适用场景 | 是否需要域名证书 |
| --- | --- | --- |
| **VLESS + Reality (Vision / XHTTP)** | **首选主力协议**，伪装大厂 TLS1.3，抗主动探测，零证书运维成本 | 不需要 |
| **Hysteria2 (QUIC)** | 弱网 / 晚高峰高丢包环境暴力提速，支持 `salamander`/`gecko` 混淆、反代伪装与 **UDP 端口跳跃** | 需要（支持 ACME 或自签） |
| **TUIC v5 (QUIC)** | 轻量原生 UDP 转发 + 0-RTT + BBR 拥塞控制 | 需要（支持 ACME 或自签） |
| **AnyTLS** | 新一代抗指纹 TLS 协议，支持自定义 Padding 方案 | 需要 |
| **Trojan** | 经典稳健协议，支持 TLS / Reality + WS / gRPC | TLS 或 Reality |
| **Shadowsocks 2022** | 极速轻量加密（`2022-blake3-aes-128-gcm` 等），可选 **ShadowTLS v3** 套壳 | 不需要 |
| **VMess** | 支持绑定 `127.0.0.1` + WebSocket，适合接入 **Cloudflare Tunnel / Argo** 兜底 | 可选 |
| **NaiveProxy** | HTTP/2 & HTTP/3 QUIC 流量特征伪装 | 需要 |

---

## 个人 VPS 最佳实践建议（搬瓦工 / 小内存 CN2 GIA 等）

1. **双协议黄金组合**：部署 1 条 **VLESS + Reality (Vision)**（TCP 稳健主力） + 1 条 **Hysteria2**（UDP 高速备用，配合端口跳跃 + DNS-01 ACME 证书）。
2. **收紧入站防火墙**：保持默认 DROP 策略，仅放行你的 SSH 端口与实际启用的入站端口；面板绑定 `127.0.0.1` 并通过 SSH 隧道管理，让公网扫描器完全发现不了面板存在。
3. **DNS-01 申请证书**：使用 Cloudflare 等 DNS API 签发 Let's Encrypt 证书，无需放行 80 端口，面板后台每 12 小时巡检并在到期前 30 天自动零停机续期。
4. **配套客户端**：
   - NAS / Linux 服务器 / 软路由：直接将订阅 URL 填入 **[`LastNever/concord-client`](https://github.com/LastNever/concord-client)**。
   - 桌面与移动端：使用官方 **[FlClash (`concord-net/FlClash`)](https://github.com/concord-net/FlClash)** 一键导入订阅。

---

## 许可证

本项目基于 [GNU General Public License v3.0](LICENSE) 开源发布，与上游 [`concord-net/concord`](https://github.com/concord-net/concord) 保持一致。
