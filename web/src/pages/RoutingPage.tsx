import { useEffect, useState } from 'react';
import { Check, Copy, Download, Link2, RefreshCw, Route, Shield, ShieldAlert } from 'lucide-react';
import { api, getBasePath } from '../api';
import { QrCode } from '../components/QrCode';
import { useI18n } from '../i18n';
import type { ServerSettings } from '../types';

function decodeBase64Utf8(b64: string): string {
  const bin = atob(b64.trim());
  const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
  return new TextDecoder().decode(bytes);
}

export function RoutingPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [settings, setSettings] = useState<ServerSettings | null>(null);
  const [panelTlsMode, setPanelTlsMode] = useState('');
  const [domainsText, setDomainsText] = useState('');
  const [customRulesText, setCustomRulesText] = useState('');
  const [saving, setSaving] = useState(false);
  const [copied, setCopied] = useState('');

  const load = async () => {
    try {
      const res = await api.getSettings();
      setSettings(res.settings);
      setDomainsText(res.settings.routing.upstreamProxy.domains.join('\n'));
      setCustomRulesText(res.settings.routing.customRules.join('\n'));
      try {
        const tls = await api.panelTls();
        setPanelTlsMode(tls.effectiveMode || '');
      } catch {
        // older backend
      }
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed to load', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  if (!settings) return null;

  const effectiveHost = (settings.appliedDomain || settings.publicHost || '').trim();
  const baseOrigin =
    effectiveHost && !effectiveHost.includes('://')
      ? `${window.location.protocol}//${effectiveHost}${
          window.location.port ? `:${window.location.port}` : ''
        }`
      : window.location.origin;

  const clashSubUrl = `${baseOrigin}${getBasePath()}/sub/${settings.subToken}`;
  const uriSubUrl = `${clashSubUrl}?format=uri`;

  const save = async () => {
    setSaving(true);
    try {
      const next: ServerSettings = {
        ...settings,
        routing: {
          ...settings.routing,
          upstreamProxy: {
            ...settings.routing.upstreamProxy,
            domains: domainsText
              .split('\n')
              .map((s) => s.trim())
              .filter(Boolean),
          },
          customRules: customRulesText
            .split('\n')
            .map((s) => s.trim())
            .filter(Boolean),
        },
      };
      const res = await api.updateSettings(next);
      setSettings(res.settings);
      if (res.reloadError) {
        notify(`Saved, reload warning: ${res.reloadError}`, true);
      } else {
        notify(lang === 'zh' ? '分流与订阅配置已保存并热重载' : 'Routing & subscription saved');
      }
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Save failed', true);
    } finally {
      setSaving(false);
    }
  };

  const rotateToken = async () => {
    try {
      const res = await api.rotateSubToken();
      setSettings({ ...settings, subToken: res.subToken });
      notify(lang === 'zh' ? '订阅 Token 已轮换' : 'Subscription token rotated');
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Rotate failed', true);
    }
  };

  const copy = (val: string, key: string) => {
    navigator.clipboard.writeText(val);
    setCopied(key);
    setTimeout(() => setCopied(''), 1500);
  };

  const localSubBase = `${getBasePath()}/sub/${settings.subToken}`;

  const downloadClashYaml = async () => {
    try {
      const res = await fetch(localSubBase, { credentials: 'include' });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const text = await res.text();
      const blob = new Blob([text], { type: 'application/yaml;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `${(settings.serverName || 'concord').replace(/[^A-Za-z0-9_-]/g, '') || 'concord'}.yaml`;
      a.click();
      URL.revokeObjectURL(url);
      notify(lang === 'zh' ? '已下载 YAML 配置文件，可直接拖入客户端导入' : 'Downloaded YAML profile');
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Download failed', true);
    }
  };

  const copyAllUris = async () => {
    try {
      const res = await fetch(`${localSubBase}?format=uri`, { credentials: 'include' });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const b64 = await res.text();
      const lines = decodeBase64Utf8(b64).trim();
      if (!lines) {
        notify(lang === 'zh' ? '当前没有已启用的节点可导出' : 'No enabled nodes to export', true);
        return;
      }
      await navigator.clipboard.writeText(lines);
      setCopied('all-uris');
      setTimeout(() => setCopied(''), 1500);
      notify(lang === 'zh' ? '已复制全部节点链接，可在客户端直接从剪贴板导入' : 'Copied all node URIs');
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Copy failed', true);
    }
  };

  return (
    <div className="space-y-5">
      {/* Private Subscription Card */}
      <div className="cs-card p-5 space-y-4">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <h2 className="text-sm font-bold flex items-center gap-2 flex-wrap">
            <Link2 className="w-4 h-4 text-[var(--accent)]" />
            {lang === 'zh' ? '订阅链接' : 'Subscription URL'}
            {settings.appliedDomain && (
              <span className="text-[11px] font-mono font-medium px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400">
                {settings.appliedDomain}
              </span>
            )}
          </h2>
          <div className="flex items-center gap-3 text-xs">
            <label className="inline-flex items-center gap-1.5 font-medium">
              <input
                type="checkbox"
                checked={settings.subEnabled}
                onChange={(e) => setSettings({ ...settings, subEnabled: e.target.checked })}
              />
              {lang === 'zh' ? '启用订阅接口' : 'Enable Endpoint'}
            </label>
            <button
              onClick={rotateToken}
              className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] font-semibold"
            >
              <RefreshCw className="w-3 h-3" />
              {lang === 'zh' ? '轮换 Token' : 'Rotate Token'}
            </button>
          </div>
        </div>

        {panelTlsMode === 'self-signed' && (
          <div className="cs-tonal border-l-4 border-l-amber-500 p-3.5 text-xs flex items-start gap-2.5">
            <ShieldAlert className="w-4 h-4 text-amber-500 shrink-0 mt-0.5" />
            <div className="space-y-1">
              <div className="font-semibold">
                {lang === 'zh'
                  ? '无域名自签模式提示：客户端无法直接拉取自签 HTTPS 订阅链接'
                  : 'Self-signed HTTPS note: clients reject untrusted HTTPS subscription URLs'}
              </div>
              <p className="text-[var(--text-secondary)]">
                {lang === 'zh'
                  ? '无域名时可直接使用下方「下载 YAML 配置文件」或「复制全部节点链接」一键导入客户端；若有域名，在「证书与续期」绑定正式证书后即可在线拉取订阅。'
                  : 'Without a domain, use "Download YAML Profile" or "Copy All Node URIs" below to import into your client. Bind a formal certificate on the Certificates page to enable online HTTPS subscriptions.'}
              </p>
            </div>
          </div>
        )}

        <div className="flex flex-wrap gap-2 text-xs">
          <button
            disabled={!settings.subEnabled}
            onClick={downloadClashYaml}
            className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-50 text-white"
          >
            <Download className="w-3.5 h-3.5" />
            {lang === 'zh' ? '下载 YAML 配置文件（无域名推荐）' : 'Download YAML Profile'}
          </button>
          <button
            disabled={!settings.subEnabled}
            onClick={copyAllUris}
            className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] disabled:opacity-50"
          >
            {copied === 'all-uris' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
            {copied === 'all-uris'
              ? t('copied')
              : lang === 'zh'
              ? '复制全部节点链接（剪贴板导入）'
              : 'Copy All Node URIs'}
          </button>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-4 items-center">
          <div className="lg:col-span-2 space-y-3 text-xs">
            <div className="space-y-1">
              <div className="flex items-center justify-between">
                <span className="font-semibold">Concord / FlClash / Mihomo YAML</span>
                <button
                  onClick={() => copy(clashSubUrl, 'clash')}
                  className="inline-flex items-center gap-1 text-[var(--accent-text)] font-semibold"
                >
                  {copied === 'clash' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                  {copied === 'clash' ? t('copied') : t('copy')}
                </button>
              </div>
              <div className="cs-tonal p-2.5 font-mono text-[11px] break-all select-all">
                {clashSubUrl}
              </div>
            </div>

            <div className="space-y-1">
              <div className="flex items-center justify-between">
                <span className="font-semibold">Base64 URI List (v2rayN / Shadowrocket)</span>
                <button
                  onClick={() => copy(uriSubUrl, 'uri')}
                  className="inline-flex items-center gap-1 text-[var(--accent-text)] font-semibold"
                >
                  {copied === 'uri' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                  {copied === 'uri' ? t('copied') : t('copy')}
                </button>
              </div>
              <div className="cs-tonal p-2.5 font-mono text-[11px] break-all select-all">
                {uriSubUrl}
              </div>
            </div>
          </div>

          <div className="flex justify-center">
            <QrCode value={clashSubUrl} size={156} />
          </div>
        </div>
      </div>

      {/* Outbound Security & WARP Chain */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <h3 className="text-sm font-bold flex items-center gap-2">
          <Shield className="w-4 h-4 text-emerald-500" />
          {lang === 'zh' ? '出口规则与上游代理' : 'Outbound Rules & Upstream Proxy'}
        </h3>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <label className="cs-tonal p-3.5 flex items-start gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              className="mt-0.5"
              checked={settings.routing.blockPrivateIps}
              onChange={(e) =>
                setSettings({
                  ...settings,
                  routing: { ...settings.routing, blockPrivateIps: e.target.checked },
                })
              }
            />
            <div>
              <div className="font-semibold">
                {lang === 'zh' ? '屏蔽私网与回环出口 (防 SSRF)' : 'Block Private & Loopback IPs'}
              </div>
              <div className="text-[var(--text-muted)] mt-0.5">
                REJECT 127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16
              </div>
            </div>
          </label>

          <label className="cs-tonal p-3.5 flex items-start gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              className="mt-0.5"
              checked={settings.routing.blockSmtp}
              onChange={(e) =>
                setSettings({
                  ...settings,
                  routing: { ...settings.routing, blockSmtp: e.target.checked },
                })
              }
            />
            <div>
              <div className="font-semibold">
                {lang === 'zh' ? '屏蔽 SMTP 发信端口 (25/465/587)' : 'Block Outbound SMTP (25/465/587)'}
              </div>
              <div className="text-[var(--text-muted)] mt-0.5">
                {lang === 'zh'
                  ? '阻止通过代理转发邮件端口流量'
                  : 'Blocks outbound mail port forwarding'}
              </div>
            </div>
          </label>
        </div>

        {/* Upstream Proxy (e.g. WARP) */}
        <div className="cs-tonal p-4 space-y-3">
          <label className="inline-flex items-center gap-2 font-semibold">
            <input
              type="checkbox"
              checked={settings.routing.upstreamProxy.enabled}
              onChange={(e) =>
                setSettings({
                  ...settings,
                  routing: {
                    ...settings.routing,
                    upstreamProxy: {
                      ...settings.routing.upstreamProxy,
                      enabled: e.target.checked,
                    },
                  },
                })
              }
            />
            <Route className="w-3.5 h-3.5 text-[var(--accent)]" />
            {lang === 'zh'
              ? '启用上游解锁分流代理（如本机 Cloudflare WARP SOCKS5 :40000）'
              : 'Enable Upstream Unlock Proxy (e.g. local WARP SOCKS5 :40000)'}
          </label>

          {settings.routing.upstreamProxy.enabled && (
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
              <label className="space-y-1">
                <span>Type</span>
                <select
                  className="cs-input font-mono"
                  value={settings.routing.upstreamProxy.proxyType}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      routing: {
                        ...settings.routing,
                        upstreamProxy: {
                          ...settings.routing.upstreamProxy,
                          proxyType: e.target.value,
                        },
                      },
                    })
                  }
                >
                  <option value="socks5">socks5</option>
                  <option value="http">http</option>
                </select>
              </label>
              <label className="space-y-1">
                <span>Server</span>
                <input
                  className="cs-input font-mono"
                  value={settings.routing.upstreamProxy.server}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      routing: {
                        ...settings.routing,
                        upstreamProxy: {
                          ...settings.routing.upstreamProxy,
                          server: e.target.value,
                        },
                      },
                    })
                  }
                />
              </label>
              <label className="space-y-1">
                <span>Port</span>
                <input
                  type="number"
                  className="cs-input font-mono"
                  value={settings.routing.upstreamProxy.port}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      routing: {
                        ...settings.routing,
                        upstreamProxy: {
                          ...settings.routing.upstreamProxy,
                          port: Number(e.target.value) || 40000,
                        },
                      },
                    })
                  }
                />
              </label>
              <label className="space-y-1 sm:col-span-3">
                <span>
                  {lang === 'zh' ? '走上游解锁代理的域名后缀（每行一个）' : 'Domain Suffixes via Upstream'}
                </span>
                <textarea
                  rows={4}
                  className="cs-input font-mono"
                  value={domainsText}
                  onChange={(e) => setDomainsText(e.target.value)}
                />
              </label>
            </div>
          )}
        </div>

        <label className="block space-y-1">
          <span className="font-semibold">
            {lang === 'zh' ? '自定义 Concord 规则（每行一条，插入在 MATCH,DIRECT 之前）' : 'Custom Rules'}
          </span>
          <textarea
            rows={3}
            className="cs-input font-mono"
            placeholder="DOMAIN-SUFFIX,ads.example.com,REJECT"
            value={customRulesText}
            onChange={(e) => setCustomRulesText(e.target.value)}
          />
        </label>

        <div className="flex justify-end">
          <button
            disabled={saving}
            onClick={save}
            className="px-5 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
          >
            {saving ? '...' : t('save')}
          </button>
        </div>
      </div>
    </div>
  );
}
