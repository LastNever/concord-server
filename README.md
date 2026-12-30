<div align="center">
  <img src="docs/logo.svg" alt="concord-server" width="460" />

  <p><strong>轻量、省心、开箱即用的个人代理服务端与 Web 管理面板</strong></p>
  <p>纯 Rust 架构（核心 <a href="https://github.com/concord-net/concord">Concord</a> + 独立面板）· 空闲内存仅约 <strong>25 MiB</strong> · 512MB 小内存 VPS 轻松长跑</p>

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

  <br />
  <img src="docs/screenshots/dashboard.png" alt="Concord Server 仪表盘" width="960" />
</div>

---

## 一条命令，装完就能用

零 Docker、不提问、免折腾。一条命令直接拥有完整代理服务端和现代 Web 管理面板：

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --acme
```

首次安装会自动为你准备好一切：

- **即刻开连**：默认预建 6 个常用节点（VLESS Reality / Hysteria2 / TUIC v5 / AnyTLS / Shadowsocks 2022 / NaiveProxy）*
- **默认加速**：自动开启 BBR + fq 与 QUIC UDP 缓冲区调优（按内存自动设安全上限）
- **安全就绪**：自动生成随机隐藏路径与 20 位强密码，自动放行本机防火墙，默认启用 HTTPS
- **有无域名都省心**：加 `--acme` 会自动安装 `acme.sh` 与 `socat` 并放行本机防火墙 `TCP 80`；无域名且 80 端口公网可达时自动尝试申请免费 **Let's Encrypt 纯 IP 正式证书**，直接浏览器绿锁 + 加密在线订阅，否则自动回退自签 HTTPS

> \* 若当前 Concord 核心版本暂未发布某协议支持（如 NaiveProxy），安装脚本会自动将其设为停用，不影响其他节点；后续在面板一键更新核心即可启用。
>
> **云主机提示**：安装脚本会自动配置本机 `ufw` / `firewalld` / `iptables`；若使用 **甲骨文 OCI、阿里云、腾讯云、AWS**，请在云控制台的安全组 / 安全列表中同步放行面板端口（默认 `TCP 2053`）与节点端口（如需申请纯 IP 证书，同时放行 `TCP 80`）。

自定义端口、隐藏路径、密码（512MB 小内存机器可加 `--swap` 自动补 512MB Swap）：

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/install.sh | \
  sudo bash -s -- --port 2053 --path /my-panel --secret "your-strong-password" --swap --acme
```

重复运行安装脚本即可平滑升级，自动保留已有端口、路径、密码、节点和证书。

---

## 为什么选 Concord Server？

大多数面板为多租户计费场景设计，装在小 VPS 上既臃肿又吃内存。**Concord Server** 专注于个人自用——保留 3x-ui 顺手的操作体验，砍掉冗余功能，从控制面板到代理核心全部使用 Rust 打造，开箱即用、安静稳定。

| 对比项 | 3x-ui + Xray / sing-box | **Concord Server** |
| --- | --- | --- |
| 实测空闲内存（ARM64 Ubuntu 24.04） | ~90 – 180 MiB | **~25 MiB** |
| 技术栈 | Go + Go | **Rust + Rust（无 GC 停顿）** |
| 系统兼容 | 视宿主机 glibc 版本而定 | 开箱通用（Debian 11–13 / Ubuntu 20–24 / Alpine / Rocky） |
| 升级体验 | 通常需整体更新或重拉镜像 | **面板与核心分离，一键热升级，失败自动回滚** |
| 配置备份 | SQLite 数据库 | 轻量 JSON，一键导出 / 恢复 |

---

## 核心亮点

- **主流协议齐备，开箱即连**
  支持 **VLESS + Reality**（Vision / XHTTP / WS / gRPC）、**Hysteria2**（混淆 / 伪装 / UDP 端口跳跃）、**TUIC v5**、**AnyTLS**、**Trojan**、**Shadowsocks 2022**（+ ShadowTLS v3）、**VMess**、**NaiveProxy**。创建节点时可一键配对生成同协议 IPv6 节点。
- **自动防火墙与网络调优**
  新增/启用节点自动放行对应 TCP/UDP 端口及端口跳跃规则，删除/停用自动回收；面板内置 **BBR + QUIC** 一键开关，随时查看状态。
- **证书一键切换，全站同步**
  支持同时管理**多张证书**，添加新证书不会覆盖旧证书。在面板选中任意一张点击「一键应用」，自动同步面板 HTTPS、订阅域名与所有 TLS 节点，续期后自动热重载不断连。
- **省心自动更新**
  面板与 Concord 核心相互独立，原生安装默认开启面板自动更新，核心也可开启定时自动更新或手动一键热升级（全程 SHA256 校验，预检失败自动回滚）。
- **干净的出口分流**
  默认屏蔽私网回环（防 SSRF）与 SMTP 发信端口（25/465/587），可轻松接入上游 SOCKS5/HTTP 代理（如本机 Cloudflare WARP）按域名解锁分流。
- **丝滑的客户端导入**
  单节点自带二维码、分享链接与 YAML 片段；提供独立订阅地址 `/sub/<token>`，直连 [`concord-client`](https://github.com/LastNever/concord-client) / FlClash / Mihomo 或 v2rayN / Shadowrocket。无域名且未开放 80 端口时，也可一键下载 YAML、复制全部节点链接，或按需开启同端口 HTTP 订阅兜底（仅放行 `/sub/`，面板登录与管理接口仍强制 HTTPS）。

---

## 界面预览

| 入站节点管理（一键模板 · 二维码 · 防火墙同步） | 多证书管理（纯 IP / 域名 / 本机同步 · 一键应用） |
| :---: | :---: |
| <img src="docs/screenshots/inbounds.png" alt="入站节点管理" /> | <img src="docs/screenshots/certs.png" alt="证书与续期管理" /> |

---

## 证书一键切换（装完随时换，无需重装）

不需要折腾复杂配置，按你的实际情况选一张证书点「一键应用」，面板 HTTPS 与节点证书就全部同步完成：

| 你的情况 | 推荐证书 | 一键切换 |
| --- | --- | --- |
| **无域名 · 80 端口可用（推荐）** | Let's Encrypt 纯 IP 正式证书 | 装机加 `--acme` 自动尝试，或执行 `concord-server tls ip`（浏览器绿锁 + 加密在线订阅，约 6 天自动续期） |
| **无域名 · 80 端口不可用** | 自签证书（默认兜底） | 装好即用，密码不裸奔；用下载 YAML / 复制链接导入，或按需开启 HTTP 订阅 |
| **已有正式证书 / 泛域名证书** | 本机已有证书同步 | 关联 1Panel / Nginx 等已有证书目录（外部续期自动同步），在面板一键应用 |
| **有域名 · 想新申请证书** | ACME 域名证书 | `concord-server tls acme 你的域名`（支持 HTTP-01 / DNS-01 自动续期） |

---

## 常用命令行

安装完成后，随时使用 `concord-server` 管理服务、证书与节点（多数命令支持 `--json` 输出）：

```bash
concord-server info           # 查看面板地址、证书状态与登录信息
concord-server doctor         # 一键自检服务、面板与核心状态
concord-server tls ip         # 无域名一键申请 Let's Encrypt 纯 IP 正式证书
concord-server tls acme 域名  # 有域名一键申请证书并自动续期
concord-server cert list      # 查看所有已管理证书
concord-server inbound list   # 查看所有节点
concord-server reset-secret   # 重置面板登录密码
concord-server upgrade-core   # 原地升级 Concord 核心
concord-server upgrade        # 升级面板
concord-server logs           # 查看实时日志
concord-server uninstall      # 卸载程序（保留数据，加 --purge 彻底清除）
```

### 卸载

按需**二选一**执行（卸载会同时移除 `concord-server` 命令本身；若要连同数据一起清理，请直接加 `--purge`）：

```bash
# 仅卸载程序与 systemd 服务（保留 /var/lib/concord-server 中的节点、配置与证书）
sudo concord-server uninstall

# 或：彻底卸载并清除所有配置、节点数据、证书与内核调优配置
sudo concord-server uninstall --purge
```

如果本机未安装命令行助手，也可以直接远程执行卸载脚本：

```bash
curl -fsSL https://raw.githubusercontent.com/LastNever/concord-server/main/scripts/uninstall.sh | \
  sudo bash -s -- --purge
```

---

<details>
<summary><strong>展开查看完整安装参数与 Docker 部署</strong></summary>

### 安装脚本参数

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `--port <PORT>` | 面板监听端口（首次安装被占用时自动随机回退） | `2053` |
| `--bind <IP>` | 面板监听地址 | `0.0.0.0` |
| `--path <PATH>` | 自定义面板访问路径（如 `/my-panel`） | 首次安装自动生成 10 位随机路径 |
| `--no-path` | 使用根路径 `/` | 关闭 |
| `--secret <SECRET>` | 自定义面板登录密码 | 自动生成 20 位随机密码 |
| `--data-dir <DIR>` | 数据、证书与核心持久化目录 | `/var/lib/concord-server` |
| `--bbr` / `--no-bbr` | 开启 / 跳过 BBR + fq + QUIC UDP 缓冲区调优 | 默认开启 |
| `--swap` | 无 Swap 时自动创建 512MB `/swapfile` | 关闭 |
| `--acme` | 安装 `acme.sh` 与 `socat`，自动放行本机防火墙 `TCP 80`（新装且 80 可达时自动尝试纯 IP 证书） | 关闭 |
| `--tls <MODE>` | 面板 HTTPS：`self-signed`（自签）、`file`（自备 PEM）、`cert`（使用已管理证书） | 首次安装 `self-signed`，升级保留 |
| `--tls-domain <DOMAIN>` | 自签证书域名（可选） | 无 |
| `--tls-cert <PATH>` / `--tls-key <PATH>` | `--tls file` 时的证书与私钥路径 | 无 |
| `--protocols <LIST>` | 预创建节点协议（如 `vless,hysteria2,tuic,anytls,shadowsocks,naive` 或 `none`） | 上述 6 个常用协议 |
| `--enable-ipv6` / `--no-ipv6` | 是否为预创建协议同时创建配对 IPv6 节点 | `--no-ipv6` |
| `--version <TAG>` | 指定安装版本 | `latest` |
| `--proxy <URL>` | 安装过程使用的下载代理 | 无 |
| `--mirror <URL>` | GitHub 下载镜像前缀 | 无 |

### Docker 部署（可选）

适合已有 Docker 环境的服务器（支持 `linux/amd64` 与 `linux/arm64`）：

```bash
curl -fsSLO https://raw.githubusercontent.com/LastNever/concord-server/main/docker-compose.yml
# 修改 docker-compose.yml 中的 CONCORD_SERVER_PATH 与 CONCORD_WEB_SECRET
docker compose up -d
```

镜像地址：`ghcr.io/lastnever/concord-server:latest`。核心持久化在挂载卷 `./data/bin/` 中，后续在面板内即可在线更新核心，无需重拉镜像。

</details>

---

## 友情链接

- [LINUX DO](https://linux.do) — 新的理想型社区

---

## 许可证

基于 [GNU General Public License v3.0](LICENSE) 开源发布。
