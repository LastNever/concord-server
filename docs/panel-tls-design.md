# Concord 面板 HTTPS / 证书模式改造方案（待确认）

> 状态：历史方案稿（v0.5.0 时期，已实现并演进）。v0.6.x 起不再对外区分“模式 A/B/C/D”或将反代作为并列模式说明，而是统一通过“多证书管理 + 一键应用切换”（Let's Encrypt 纯 IP 正式证书 / 自签兜底 / 本机已有证书同步 / ACME 域名证书）覆盖所有场景；`tls off` 仅作为底层兼容选项保留。

## 0. 先回答关键问题：反代成立吗？「一键应用证书」在反代下能用到节点吗？

**能。反代和节点证书是两条完全独立的链路，互不影响。**

- 反向代理（1Panel/OpenResty/Nginx/Caddy）只代理 **HTTP**：面板 Web UI 和订阅链接（`/sub/...`）。
- 节点协议的 TLS 由 **Concord 核心自己终止**，不经过任何 HTTP 反代：
  - Hysteria2 / TUIC 是 UDP/QUIC，TLS 握手在 QUIC 里完成；
  - Trojan / VLESS+TLS / VMess+TLS / Anytls / Naive 是 TCP+TLS，核心直接读证书文件；
  - Reality 不用证书（借用目标站），Shadowsocks 不用证书。
- 「一键应用证书」按钮做的事（`apply_cert`）是把证书域名写入每个需要 TLS 的入站的
  `tls_domain` / `tls_sni` / `skip_cert_verify`，并锁定全局 `applied_domain` / `public_host`，
  然后核心重载配置读 `certs/<domain>/fullchain.pem`。**这条链路与面板怎么访问（直连 HTTPS / 反代 / 明文）无关。**

所以反代场景完全成立，且是已有用户的存量形态，必须继续支持。反代下唯一要注意的是：
应用证书后全局域名被锁定为该域名，反代的站点域名要与之一致，订阅链接才会正确。

## 1. 四种模式

统一概念：**面板 TLS 来源**与**节点证书**是两个维度，但默认应由同一张"已应用证书"驱动，
避免用户配两遍。模式定义如下：

### 模式 A：无域名
- 场景：纯 IP 访问（新购 VPS、临时节点、搬瓦工没绑域名时）。
- 面板：自签 HTTPS（默认）。浏览器警告一次，但传输加密、密码不裸奔。
  - 改进点：自签证书 SAN 应包含公网 IP（当前只写域名/localhost，IP 访问时证书名不匹配，
    警告更重）。安装时探测公网 IP 写入 SAN；IP 变化时可一键重新生成。
- 节点：Reality / Shadowsocks 天然不需要域名；Hysteria2/TUIC 用自签 + `skip_cert_verify`。
- 安装脚本：默认即此模式，零提问。

### 模式 B：有域名 + 可复用证书（甲骨文 + 1Panel 型）
- 场景：机器上已有正式证书（1Panel / Nginx / Caddy / Certbot 管理），或泛域名证书可复用。
- 证书来源：`local-sync` 关联本机证书目录，后台每小时同步，外部续期自动跟上（已有功能）。
- 面板：`cert` 模式选用该托管证书 + 热重载（v0.4.1 已实现）。
- 节点：一键应用同一张证书（已有功能）。
- 改造点：**一键应用时同步切换面板 TLS**。现在应用证书只改节点和全局域名，面板 TLS
  还要单独改 env。应改为：应用证书 ⇒ 面板自动切到该证书（可勾选"同时用于面板 HTTPS"，默认开）；
  解除应用 ⇒ 面板回退自签。env 显式配置时 env 优先（高级用户逃生口）。

### 模式 C：有域名 + 新申请独立证书并自动续签（搬瓦工型）
- 场景：小机器、无反代、无现成证书，但有域名指向它。
- 申请方式二选一：
  - **DNS-01**（推荐）：需要 DNS 服务商 API（如 Cloudflare Token）。不占端口、支持泛域名、
    与节点端口无冲突。acme.sh 已支持（项目已有 ACME 功能）。
  - **HTTP-01**：需要 80 端口空闲且域名解析到本机。小机器通常 80 空着，可行；
    但若用户后来装反代占 80，续签会失败，需在 UI 明示。
- 面板 + 节点：申请成功后自动一键应用（同模式 B 的联动），续签后热重载（已有）。
- 改造点：安装脚本和 Web 端提供"域名 + 申请方式"一条龙：填域名 → 选 DNS-01（填 Token）
  或 HTTP-01 → 申请 → 应用 → 面板切正式证书。失败时回退自签并给出明确原因（解析未生效/80 被占/Token 权限）。

### 模式 D：反代（存量兼容）
- 场景：已有 1Panel/Nginx/Caddy，面板走反代 HTTPS。
- 面板：`off`（明文 HTTP，仅监听 127.0.0.1 更安全），Cookie Secure 靠 `X-Forwarded-Proto`（已有）。
- 节点：一键应用证书照常（见第 0 节，与反代无关）。
- 改造点：
  - 安装脚本 `--tls off` 时默认建议 `--bind 127.0.0.1`，避免明文面板暴露公网；
  - Web 设置页明示当前模式为"反代/明文"，防止用户误以为面板已加密；
  - 一键应用时若面板为 off，不动面板，只改节点（与模式 B 的联动区分）。

### 模式判定与优先级
1. env 显式 `CONCORD_PANEL_TLS` 最高优先（运维/自动化逃生口）；
2. 其次 Web 端设置（持久化到 store，面板重启生效或热切换）；
3. 默认：有已应用证书 → 用它；否则自签。
   - 即新装默认 A，用户在 Web 里应用证书后自动进入 B/C，无需改 env、无需重装。

## 2. 三个改造面

### 2.1 后端（concord-serverd）
- 面板 TLS 配置从"仅 env"改为"env 覆盖 > store 设置 > 默认推导"；
- 面板 TLS 热切换：应用/解除证书时不重启进程切换证书（复用 v0.4.1 热重载通道）；
- 自签证书 SAN 包含公网 IP + localhost + 可选域名；
- 新增 API：`GET/PUT /api/panel-tls`（查当前模式/证书信息/切换），供 Web 与 CLI 共用；
- 证书申请失败原因结构化返回（DNS 未解析、80 被占用、Token 无效等）。

### 2.2 安装脚本（install.sh）
- 新增 `--domain <DOMAIN>` 一站式参数，配合 `--tls` 表达四种模式：
  - 无参数 → A（自签）；
  - `--domain x.com --tls cert` → B（关联已有证书目录，`--cert-dir` 指定来源）；
  - `--domain x.com --tls acme-dns --dns-token ...` / `--tls acme-http` → C；
  - `--tls off --bind 127.0.0.1` → D；
- 交互模式增加一问："面板访问方式：1) IP+自签（默认）2) 域名+已有证书 3) 域名+新申请 4) 反代"；
- 升级时保留现有模式，不擅自切换（已有逻辑延续）。

### 2.3 Web 端
- 设置页新增「面板 HTTPS」区块：当前模式、当前证书（颁发者/域名/到期）、切换入口；
- 证书页一键应用增加勾选项"同时用于面板 HTTPS"（默认开，模式 D 时禁用并说明）；
- 模式 C 申请流程向导（域名 → 方式 → Token/80 检查 → 结果）；
- 模式 A 时在面板顶部轻提示"当前为自签证书，有域名可升级为正式证书"（可关闭）。

### 2.4 CLI（面向人 + AI）
现状：`concord-server` 只有 status/start/stop/logs/info/reset-secret/bbr/upgrade-core/upgrade/uninstall，
改配置只能重跑安装脚本。改造为真正的管理 CLI，**所有操作幂等、支持 `--json` 输出**，
AI 部署时一条命令完成、一条命令验证，不用解析人类文本：

```bash
concord-server info --json            # 版本/模式/面板URL/证书到期/节点数
concord-server tls status --json      # 当前面板 TLS 模式与证书信息
concord-server tls self-signed [--domain x.com]
concord-server tls use-cert <domain>  # 模式 B：选用托管证书（含一键应用联动）
concord-server tls acme <domain> --dns cloudflare --token <T>   # 模式 C
concord-server tls acme <domain> --http
concord-server tls off                # 模式 D
concord-server cert list --json
concord-server cert link <domain> --dir /path/to/1panel/ssl   # local-sync
concord-server cert apply <domain> [--prefix sub] [--panel|--no-panel]
concord-server doctor --json          # 自检：端口占用/DNS解析/证书到期/核心状态
```

实现方式：CLI 调本机面板 API（127.0.0.1 + secret），与 Web 共用同一套后端逻辑，
不另写一份。`--json` 输出稳定字段，退出码区分成功/参数错/执行失败，方便 AI 判断。

## 3. 实施顺序（建议）

1. 后端：store 化面板 TLS 设置 + 热切换 + 自签 SAN 含 IP + `/api/panel-tls`；
2. Web：设置页区块 + 一键应用联动勾选；
3. CLI：tls/cert/info/doctor 子命令 + `--json`；
4. 安装脚本：`--domain` 一站式 + 交互一问；
5. 模式 C 向导（Web + CLI 共用后端申请逻辑）；
6. 文档：README 四种模式对照表 + AI 部署示例（一条命令装好）。

每步独立可发布，不要求用户重装；存量用户（模式 D / 已自签）行为不变。

## 4. 待确认的问题

1. 一键应用默认联动面板 TLS，是否同意？（模式 D 除外）
2. 模式 C 默认推荐 DNS-01 还是 HTTP-01？（我推荐 DNS-01 为主、HTTP-01 兜底）
3. CLI 是否就按上面命令集做？有没有要增删的（比如节点增删也进 CLI）？
4. 版本号：这套改造发 v0.5.0 是否合适？
