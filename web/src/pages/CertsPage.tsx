import { useEffect, useState } from 'react';
import { Award, CheckCircle2, Plus, RefreshCw, ShieldAlert, Trash2 } from 'lucide-react';
import { api } from '../api';
import { useI18n } from '../i18n';
import type { CertView } from '../types';

export function CertsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [certs, setCerts] = useState<CertView[]>([]);
  const [acmeAvailable, setAcmeAvailable] = useState(false);
  const [mode, setMode] = useState<'local-sync' | 'acme-dns' | 'acme-http' | 'self-signed' | 'manual'>(
    'acme-dns'
  );
  const [domain, setDomain] = useState('');
  const [email, setEmail] = useState('');
  const [ca, setCa] = useState('letsencrypt');
  const [dnsProvider, setDnsProvider] = useState('dns_cf');
  const [dnsEnvText, setDnsEnvText] = useState('CF_Token=');
  const [sourceCertPath, setSourceCertPath] = useState('');
  const [sourceKeyPath, setSourceKeyPath] = useState('');
  const [certPem, setCertPem] = useState('');
  const [keyPem, setKeyPem] = useState('');
  const [busy, setBusy] = useState(false);

  const load = async () => {
    try {
      const res = await api.listCerts();
      setCerts(res.certs);
      setAcmeAvailable(res.acmeAvailable);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed to list certs', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const handleCreate = async () => {
    if (!domain.trim()) {
      notify(lang === 'zh' ? '请填写域名' : 'Domain is required', true);
      return;
    }
    setBusy(true);
    try {
      if (mode === 'self-signed') {
        await api.createSelfSigned(domain.trim());
      } else if (mode === 'local-sync') {
        await api.linkLocalCert({
          domain: domain.trim(),
          sourceCertPath: sourceCertPath.trim(),
          sourceKeyPath: sourceKeyPath.trim(),
          autoRenew: true,
        });
      } else if (mode === 'manual') {
        await api.saveManualCert({ domain: domain.trim(), certPem, keyPem });
      } else {
        const dnsEnv: Record<string, string> = {};
        if (mode === 'acme-dns') {
          for (const line of dnsEnvText.split('\n')) {
            const idx = line.indexOf('=');
            if (idx > 0) {
              dnsEnv[line.slice(0, idx).trim()] = line.slice(idx + 1).trim();
            }
          }
        }
        await api.issueAcme({
          domain: domain.trim(),
          mode,
          email: email.trim(),
          dnsProvider: dnsProvider.trim(),
          dnsEnv,
          ca,
          autoRenew: true,
        });
      }
      notify(
        lang === 'zh'
          ? '证书已签发并写入 Concord 目录（支持零停机热重载）'
          : 'Certificate installed into Concord home dir'
      );
      setDomain('');
      setSourceCertPath('');
      setSourceKeyPath('');
      setCertPem('');
      setKeyPem('');
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Certificate operation failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleRenew = async (d: string) => {
    setBusy(true);
    try {
      await api.renewCert(d);
      notify(lang === 'zh' ? `${d} 续期成功` : `Renewed ${d}`);
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Renew failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (d: string) => {
    if (!window.confirm(`Delete certificate ${d}?`)) return;
    try {
      await api.deleteCert(d);
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Delete failed', true);
    }
  };

  return (
    <div className="space-y-5">
      {/* Issue / Add Form */}
      <div className="cs-card p-5 space-y-4">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <h2 className="text-sm font-bold flex items-center gap-2">
            <Award className="w-4 h-4 text-[var(--accent)]" />
            {t('issueCert')}
          </h2>
          <span
            className={`text-xs px-2.5 py-1 rounded-full font-medium ${
              acmeAvailable
                ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                : 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
            }`}
          >
            {acmeAvailable
              ? 'acme.sh Ready (Auto-Renew Active)'
              : lang === 'zh'
              ? '未检测到 acme.sh（可执行 install.sh --acme 安装）'
              : 'acme.sh not found (run install.sh --acme)'}
          </span>
        </div>

        <div className="flex flex-wrap gap-2 text-xs">
          {(
            [
              ['acme-dns', 'ACME DNS-01（免开 80 端口）'],
              ['acme-http', 'ACME HTTP-01 (:80)'],
              ['local-sync', '本机已有证书目录（1Panel / Nginx）'],
              ['self-signed', 'ECDSA 自签证书'],
              ['manual', '手动粘贴 PEM'],
            ] as const
          ).map(([k, label]) => (
            <button
              key={k}
              onClick={() => setMode(k)}
              className={`px-3 py-1.5 rounded-xl font-semibold transition ${
                mode === k
                  ? 'bg-[var(--accent)] text-white'
                  : 'bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]'
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
          <label className="space-y-1">
            <span>{lang === 'zh' ? '域名 (FQDN)' : 'Domain (FQDN)'}</span>
            <input
              className="cs-input font-mono"
              placeholder="node.example.com"
              value={domain}
              onChange={(e) => setDomain(e.target.value)}
            />
          </label>

          {(mode === 'acme-http' || mode === 'acme-dns') && (
            <>
              <label className="space-y-1">
                <span>CA Server</span>
                <select className="cs-input" value={ca} onChange={(e) => setCa(e.target.value)}>
                  <option value="letsencrypt">Let&apos;s Encrypt (EC-256)</option>
                  <option value="zerossl">ZeroSSL (EC-256)</option>
                </select>
              </label>
              <label className="space-y-1">
                <span>Email ({lang === 'zh' ? '可选' : 'Optional'})</span>
                <input
                  className="cs-input"
                  placeholder="admin@example.com"
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                />
              </label>
            </>
          )}

          {mode === 'acme-dns' && (
            <>
              <label className="space-y-1">
                <span>acme.sh DNS Provider</span>
                <select
                  className="cs-input font-mono"
                  value={dnsProvider}
                  onChange={(e) => {
                    setDnsProvider(e.target.value);
                    if (e.target.value === 'dns_cf') setDnsEnvText('CF_Token=');
                    else if (e.target.value === 'dns_ali')
                      setDnsEnvText('Ali_Key=\nAli_Secret=');
                    else if (e.target.value === 'dns_dp') setDnsEnvText('DP_Id=\nDP_Key=');
                  }}
                >
                  <option value="dns_cf">Cloudflare (dns_cf)</option>
                  <option value="dns_ali">AliDNS (dns_ali)</option>
                  <option value="dns_dp">DNSPod (dns_dp)</option>
                  <option value="dns_gd">GoDaddy (dns_gd)</option>
                </select>
              </label>
              <label className="space-y-1 sm:col-span-2">
                <span>
                  {lang === 'zh'
                    ? 'DNS API 环境变量（每行一个 KEY=VALUE，签发后由 acme.sh 自动保存用于续期）'
                    : 'DNS API Environment Variables (KEY=VALUE per line)'}
                </span>
                <textarea
                  rows={3}
                  className="cs-input font-mono"
                  value={dnsEnvText}
                  onChange={(e) => setDnsEnvText(e.target.value)}
                />
              </label>
            </>
          )}

          {mode === 'local-sync' && (
            <>
              <label className="space-y-1 sm:col-span-2">
                <span>
                  {lang === 'zh'
                    ? '宿主机证书文件路径（如 1Panel: /data/1panel/www/sites/<域名>/ssl/fullchain.pem）'
                    : 'Host Certificate File Path (fullchain.pem)'}
                </span>
                <input
                  className="cs-input font-mono"
                  placeholder="/data/1panel/www/sites/example.com/ssl/fullchain.pem"
                  value={sourceCertPath}
                  onChange={(e) => setSourceCertPath(e.target.value)}
                />
              </label>
              <label className="space-y-1 sm:col-span-2">
                <span>
                  {lang === 'zh'
                    ? '宿主机私钥文件路径（如 /data/1panel/www/sites/<域名>/ssl/privkey.pem）'
                    : 'Host Private Key File Path (privkey.pem)'}
                </span>
                <input
                  className="cs-input font-mono"
                  placeholder="/data/1panel/www/sites/example.com/ssl/privkey.pem"
                  value={sourceKeyPath}
                  onChange={(e) => setSourceKeyPath(e.target.value)}
                />
              </label>
            </>
          )}

          {mode === 'manual' && (
            <>
              <label className="space-y-1 sm:col-span-2">
                <span>Fullchain Certificate PEM</span>
                <textarea
                  rows={4}
                  className="cs-input font-mono"
                  placeholder="-----BEGIN CERTIFICATE-----"
                  value={certPem}
                  onChange={(e) => setCertPem(e.target.value)}
                />
              </label>
              <label className="space-y-1 sm:col-span-2">
                <span>Private Key PEM</span>
                <textarea
                  rows={4}
                  className="cs-input font-mono"
                  placeholder="-----BEGIN PRIVATE KEY-----"
                  value={keyPem}
                  onChange={(e) => setKeyPem(e.target.value)}
                />
              </label>
            </>
          )}
        </div>

        <div className="flex items-center justify-between flex-wrap gap-2">
          <p className="text-[11px] text-[var(--text-muted)]">
            {lang === 'zh'
              ? '提示：所有证书均以真实文件原子写入 Concord home 目录，避免符号链接拒绝并触发 Concord 自动热更新。'
              : 'Certs are atomically written as regular files inside Concord home dir for automatic zero-downtime hot reload.'}
          </p>
          <button
            disabled={busy}
            onClick={handleCreate}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
          >
            <Plus className="w-3.5 h-3.5" />
            {busy ? '...' : t('issueCert')}
          </button>
        </div>
      </div>

      {/* Managed Cert List */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {certs.map((c) => {
          const days = c.info?.daysRemaining ?? 0;
          const healthy = c.exists && c.info && !c.info.expired && days > 14;
          return (
            <div key={c.domain} className="cs-card p-5 space-y-3">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="flex items-center gap-2">
                    {healthy ? (
                      <CheckCircle2 className="w-4 h-4 text-emerald-500" />
                    ) : (
                      <ShieldAlert className="w-4 h-4 text-amber-500" />
                    )}
                    <span className="font-bold font-mono">{c.domain}</span>
                  </div>
                  <div className="text-xs text-[var(--text-muted)] mt-1">
                    {c.provider}
                    {c.info ? ` · ${c.info.issuer}` : ''}
                    {c.autoRenew ? ' · Auto-Renew' : ''}
                  </div>
                </div>
                {c.info && (
                  <span
                    className={`text-xs font-bold tabular-nums px-2.5 py-0.5 rounded-full ${
                      c.info.expired
                        ? 'bg-rose-500/15 text-rose-500'
                        : days <= 30
                        ? 'bg-amber-500/15 text-amber-600'
                        : 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                    }`}
                  >
                    {c.info.expired ? 'EXPIRED' : `${days}d`}
                  </span>
                )}
              </div>

              <div className="text-[11px] font-mono text-[var(--text-muted)] cs-tonal p-2.5 truncate">
                {c.provider === 'local-sync' && c.sourceCertPath
                  ? `src: ${c.sourceCertPath}`
                  : c.certPath}
              </div>

              {c.lastError && <p className="text-xs text-rose-500 font-mono">{c.lastError}</p>}

              <div className="flex justify-end gap-2">
                {(c.provider.startsWith('acme-') || c.provider === 'local-sync') && (
                  <button
                    disabled={busy}
                    onClick={() => handleRenew(c.domain)}
                    className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg text-xs font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                    {c.provider === 'local-sync'
                      ? lang === 'zh'
                        ? '立即同步'
                        : 'Sync Now'
                      : t('renewNow')}
                  </button>
                )}
                <button
                  onClick={() => handleDelete(c.domain)}
                  className="p-1.5 rounded-lg bg-rose-500/10 text-rose-500 hover:bg-rose-500/20"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
