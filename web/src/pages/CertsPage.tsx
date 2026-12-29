import { useEffect, useState } from 'react';
import {
  Award,
  Check,
  CheckCircle2,
  Copy,
  ExternalLink,
  FolderSync,
  Globe,
  Lock,
  Plus,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Trash2,
  Unlock,
  X,
} from 'lucide-react';
import { api, buildPanelUrl } from '../api';
import { useI18n } from '../i18n';
import type { CertView } from '../types';

export function CertsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [subTab, setSubTab] = useState<'existing' | 'add'>('existing');
  const [certs, setCerts] = useState<CertView[]>([]);
  const [acmeAvailable, setAcmeAvailable] = useState(false);
  const [appliedCertDomain, setAppliedCertDomain] = useState('');
  const [appliedDomain, setAppliedDomain] = useState('');
  const [panelTlsMode, setPanelTlsMode] = useState('');
  const [applyModalCert, setApplyModalCert] = useState<CertView | null>(null);
  const [wildcardPrefix, setWildcardPrefix] = useState('');
  const [applyToPanel, setApplyToPanel] = useState(true);
  const [justAppliedUrl, setJustAppliedUrl] = useState('');
  const [copiedUrl, setCopiedUrl] = useState(false);

  // Add-certificate form states
  const [mode, setMode] = useState<
    'local-sync' | 'acme-dns' | 'acme-http' | 'acme-ip' | 'self-signed' | 'manual'
  >('local-sync');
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
      setAppliedCertDomain(res.appliedCertDomain || '');
      setAppliedDomain(res.appliedDomain || '');
      try {
        const tls = await api.panelTls();
        setPanelTlsMode(tls.effectiveMode || '');
      } catch {
        // older backend
      }
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed to list certs', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const certKey = (c: CertView) => c.id || c.domain;
  const schemeForPanel = panelTlsMode === 'off' ? 'http:' : 'https:';
  const safePanelHost = (domainValue: string) =>
    domainValue && !domainValue.endsWith('.local') && !domainValue.startsWith('*.')
      ? domainValue
      : window.location.hostname;
  const activePanelUrl = appliedDomain ? buildPanelUrl(safePanelHost(appliedDomain), schemeForPanel) : '';

  const copyPanelUrl = (url: string) => {
    navigator.clipboard.writeText(url);
    setCopiedUrl(true);
    setTimeout(() => setCopiedUrl(false), 1500);
  };

  const modalIsWildcard = Boolean(applyModalCert?.info?.isWildcard && applyModalCert.info.wildcardBase);
  const modalPreviewDomain = applyModalCert
    ? modalIsWildcard
      ? wildcardPrefix.trim()
        ? `${wildcardPrefix.trim().toLowerCase()}.${applyModalCert.info!.wildcardBase}`
        : `<prefix>.${applyModalCert.info!.wildcardBase}`
      : applyModalCert.info?.sans?.find((s) => s && !s.startsWith('*.')) ||
        applyModalCert.domain.replace(/^\*\./, '')
    : '';
  const modalPreviewUrl =
    applyModalCert && !modalPreviewDomain.startsWith('<')
      ? buildPanelUrl(safePanelHost(modalPreviewDomain), schemeForPanel)
      : '';

  const openApplyCert = (c: CertView) => {
    const id = certKey(c);
    if (c.info?.isWildcard && c.info.wildcardBase) {
      if (id === appliedCertDomain && appliedDomain.endsWith(`.${c.info.wildcardBase}`)) {
        setWildcardPrefix(appliedDomain.slice(0, -(c.info.wildcardBase.length + 1)));
      } else {
        setWildcardPrefix('');
      }
      setApplyToPanel(true);
      setApplyModalCert(c);
      return;
    }
    void executeApply(c, '', true);
  };

  const handleCreate = async () => {
    const cleanDomain = domain.trim();
    if (!cleanDomain && mode !== 'local-sync' && mode !== 'manual') {
      notify(lang === 'zh' ? '请填写证书标识或域名' : 'Domain is required', true);
      return;
    }
    setBusy(true);
    try {
      if (mode === 'self-signed') {
        await api.createSelfSigned(cleanDomain);
      } else if (mode === 'local-sync') {
        await api.linkLocalCert({
          domain: cleanDomain,
          sourceCertPath: sourceCertPath.trim(),
          sourceKeyPath: sourceKeyPath.trim(),
        });
      } else if (mode === 'manual') {
        await api.saveManualCert({ domain: cleanDomain, certPem, keyPem });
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
          domain: cleanDomain,
          mode: mode === 'acme-ip' ? 'acme-http' : mode,
          email: email.trim(),
          dnsProvider: mode === 'acme-dns' ? dnsProvider.trim() : '',
          dnsEnv,
          ca: mode === 'acme-ip' ? 'letsencrypt' : ca,
          autoRenew: true,
        });
      }
      notify(
        lang === 'zh'
          ? '证书已添加并写入 Concord 目录（不会覆盖已有证书），可在卡片上点击「应用证书」'
          : 'Certificate added without overwriting existing ones; click Apply on its card'
      );
      setDomain('');
      setSourceCertPath('');
      setSourceKeyPath('');
      setCertPem('');
      setKeyPem('');
      setSubTab('existing');
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Certificate operation failed', true);
    } finally {
      setBusy(false);
    }
  };

  const executeApply = async (cert: CertView, prefix: string, panel: boolean) => {
    setBusy(true);
    try {
      const id = certKey(cert);
      const res = await api.applyCert(id, prefix, panel);
      const nextScheme = res.panelEffectiveMode === 'off' ? 'http:' : 'https:';
      const url = buildPanelUrl(safePanelHost(res.appliedDomain), nextScheme);
      setJustAppliedUrl(url);
      setApplyModalCert(null);
      if (res.panelSwitchError) {
        notify(
          lang === 'zh'
            ? `已应用域名 ${res.appliedDomain}（节点已更新，但面板 HTTPS 热切换失败：${res.panelSwitchError}）`
            : `Applied ${res.appliedDomain}, but panel TLS hot-switch failed: ${res.panelSwitchError}`,
          true
        );
      } else {
        notify(
          lang === 'zh'
            ? `已应用域名 ${res.appliedDomain}（更新 ${res.updatedInbounds} 个节点）· 面板地址：${url}`
            : `Applied ${res.appliedDomain} (${res.updatedInbounds} inbounds) · Panel URL: ${url}`
        );
      }
      await load();
      window.scrollTo({ top: 0, behavior: 'smooth' });
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Apply failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleConfirmModalApply = async () => {
    if (!applyModalCert) return;
    if (modalIsWildcard && !wildcardPrefix.trim()) {
      notify(
        lang === 'zh'
          ? '泛域名证书必须输入子域名前缀（例如 jp、node）'
          : 'Subdomain prefix is required for wildcard certificates',
        true
      );
      return;
    }
    await executeApply(
      applyModalCert,
      modalIsWildcard ? wildcardPrefix.trim() : '',
      applyToPanel
    );
  };

  const handleUnapply = async () => {
    if (
      !window.confirm(
        lang === 'zh'
          ? '解除应用后将允许在设置页和节点页重新手动修改域名（已生成的节点不会被删除），确认继续？'
          : 'Unapply certificate domain lock so domains can be edited manually again?'
      )
    ) {
      return;
    }
    setBusy(true);
    try {
      await api.unapplyCert();
      notify(lang === 'zh' ? '已解除证书域名锁定' : 'Certificate domain lock cleared');
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Unapply failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleRenew = async (d: string, isLocal: boolean) => {
    setBusy(true);
    try {
      await api.renewCert(d);
      notify(
        isLocal
          ? lang === 'zh'
            ? `${d} 已从宿主机目录重新同步`
            : `Synced ${d} from host path`
          : lang === 'zh'
          ? `${d} 续期成功`
          : `Renewed ${d}`
      );
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Operation failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (d: string) => {
    if (
      !window.confirm(
        lang === 'zh' ? `确认删除证书 ${d}？` : `Delete certificate ${d}?`
      )
    ) {
      return;
    }
    try {
      await api.deleteCert(d);
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Delete failed', true);
    }
  };

  const providerLabel = (c: CertView) => {
    if (c.provider === 'local-sync') {
      return lang === 'zh' ? '本地目录同步（外部维护）' : 'Local Sync (External)';
    }
    if (c.provider === 'acme-dns') {
      return lang === 'zh' ? 'ACME DNS-01 · 自动续期' : 'ACME DNS-01 · Auto-Renew';
    }
    if (c.provider === 'acme-http') {
      return lang === 'zh' ? 'ACME HTTP-01 · 自动续期' : 'ACME HTTP-01 · Auto-Renew';
    }
    if (c.provider === 'self-signed') {
      return lang === 'zh' ? '自签证书' : 'Self-Signed';
    }
    return lang === 'zh' ? '手动导入' : 'Manual PEM';
  };

  return (
    <div className="space-y-5">
      {/* Top Tabs */}
      <div className="flex items-center justify-between flex-wrap gap-3">
        <div className="inline-flex p-1 rounded-2xl bg-[var(--bg-tonal)] gap-1 text-xs">
          <button
            onClick={() => setSubTab('existing')}
            className={`inline-flex items-center gap-2 px-4 py-2 rounded-xl font-semibold transition ${
              subTab === 'existing'
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
            }`}
          >
            <Award className="w-3.5 h-3.5 text-[var(--accent)]" />
            {lang === 'zh' ? '已有证书' : 'Existing Certificates'}
            <span className="px-1.5 py-0.5 rounded-full text-[10px] font-bold bg-[var(--accent-soft)] text-[var(--accent-text)] tabular-nums">
              {certs.length}
            </span>
          </button>
          <button
            onClick={() => setSubTab('add')}
            className={`inline-flex items-center gap-2 px-4 py-2 rounded-xl font-semibold transition ${
              subTab === 'add'
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
            }`}
          >
            <Plus className="w-3.5 h-3.5 text-[var(--accent)]" />
            {lang === 'zh' ? '添加证书' : 'Add Certificate'}
          </button>
        </div>

        {appliedDomain && (
          <div className="inline-flex items-center gap-2 px-3 py-1.5 rounded-xl bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 text-xs font-medium">
            <Lock className="w-3.5 h-3.5" />
            <span>
              {lang === 'zh' ? '已应用域名：' : 'Active Domain: '}
              <strong className="font-mono">{appliedDomain}</strong>
            </span>
          </div>
        )}
      </div>

      {/* TAB 1: Existing Certificates */}
      {subTab === 'existing' && (
        <div className="space-y-5">
          {/* Active Applied Cert Banner */}
          {appliedDomain && (
            <div
              className={`cs-card p-4 border-l-4 border-l-emerald-500 space-y-3 text-xs ${
                justAppliedUrl ? 'ring-2 ring-emerald-500/35' : ''
              }`}
            >
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                <div className="space-y-1">
                  <div className="font-bold flex items-center gap-2 text-emerald-700 dark:text-emerald-400">
                    <Lock className="w-4 h-4" />
                    {lang === 'zh'
                      ? `已应用证书域名：${appliedDomain}`
                      : `Active Applied Domain: ${appliedDomain}`}
                  </div>
                  <p className="text-[var(--text-secondary)]">
                    {lang === 'zh'
                      ? `来源证书 ${appliedCertDomain}。面板 HTTPS、订阅链接与所有 TLS 节点已同步并锁定。`
                      : `Using cert ${appliedCertDomain}. Panel HTTPS, subscriptions, and TLS inbounds are synced and locked.`}
                  </p>
                </div>
                <button
                  disabled={busy}
                  onClick={async () => {
                    setJustAppliedUrl('');
                    await handleUnapply();
                  }}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] shrink-0"
                >
                  <Unlock className="w-3.5 h-3.5" />
                  {lang === 'zh' ? '解除应用' : 'Unapply'}
                </button>
              </div>
              {activePanelUrl && (
                <div className="cs-tonal px-3 py-2.5 flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="text-[var(--text-muted)] shrink-0 font-medium">
                      {lang === 'zh' ? '面板地址' : 'Panel URL'}:
                    </span>
                    <a
                      href={activePanelUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="font-mono font-semibold text-[var(--accent-text)] hover:underline truncate"
                    >
                      {activePanelUrl}
                    </a>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      onClick={() => copyPanelUrl(activePanelUrl)}
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-semibold"
                    >
                      {copiedUrl ? <Check className="w-3 h-3 text-emerald-500" /> : <Copy className="w-3 h-3" />}
                      {copiedUrl ? t('copied') : t('copy')}
                    </button>
                    <a
                      href={activePanelUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white font-semibold"
                    >
                      <ExternalLink className="w-3 h-3" />
                      {lang === 'zh' ? '打开' : 'Open'}
                    </a>
                  </div>
                </div>
              )}
            </div>
          )}

          {certs.length === 0 ? (
            <div className="cs-card p-10 text-center space-y-3">
              <Award className="w-10 h-10 mx-auto text-[var(--text-muted)] opacity-50" />
              <div className="font-semibold text-sm">
                {lang === 'zh' ? '还没有已管理的证书' : 'No certificates yet'}
              </div>
              <p className="text-xs text-[var(--text-muted)]">
                {lang === 'zh'
                  ? '可关联宿主机已有证书目录（如 1Panel / Nginx），或通过 ACME 新申请并自动续期。'
                  : 'Link an existing host certificate directory or issue a new certificate with ACME.'}
              </p>
              <button
                onClick={() => setSubTab('add')}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
              >
                <Plus className="w-3.5 h-3.5" />
                {lang === 'zh' ? '去添加证书' : 'Add Certificate'}
              </button>
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {certs.map((c) => {
                const id = certKey(c);
                const days = c.info?.daysRemaining ?? 0;
                const totalDays =
                  c.info?.notBefore && c.info?.notAfter
                    ? (Date.parse(c.info.notAfter) - Date.parse(c.info.notBefore)) / 86400000
                    : 90;
                const isShortLived = totalDays > 0 && totalDays <= 14;
                const healthy =
                  c.exists && c.info && !c.info.expired && (isShortLived ? days >= 2 : days > 14);
                const warnSoon = isShortLived ? days < 2 : days <= 30;
                const isApplied = id === appliedCertDomain && Boolean(appliedDomain);
                const isLocal = c.provider === 'local-sync';
                const isWildcard = Boolean(c.info?.isWildcard);

                return (
                  <div
                    key={id}
                    className={`cs-card p-5 space-y-3 transition border ${
                      isApplied
                        ? 'border-emerald-500/45'
                        : 'border-[var(--border-subtle)]'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="flex items-center gap-2 flex-wrap">
                          {healthy ? (
                            <CheckCircle2 className="w-4 h-4 text-emerald-500 shrink-0" />
                          ) : (
                            <ShieldAlert className="w-4 h-4 text-amber-500 shrink-0" />
                          )}
                          <span className="font-bold font-mono truncate">{c.domain}</span>
                          {id !== c.domain && (
                            <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-[var(--bg-tonal)] text-[var(--text-secondary)]">
                              #{id}
                            </span>
                          )}
                          {isWildcard && (
                            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-indigo-500/15 text-indigo-600 dark:text-indigo-300">
                              *.{c.info?.wildcardBase}
                            </span>
                          )}
                          {isApplied && (
                            <span className="inline-flex items-center gap-1 text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400">
                              <Check className="w-3 h-3" />
                              {lang === 'zh' ? '已应用' : 'Applied'}
                            </span>
                          )}
                        </div>
                        <div className="text-xs text-[var(--text-muted)] mt-1">
                          {providerLabel(c)}
                          {c.info?.issuer ? ` · ${c.info.issuer}` : ''}
                        </div>
                      </div>
                      {c.info && (
                        <span
                          className={`text-xs font-bold tabular-nums px-2.5 py-0.5 rounded-full shrink-0 ${
                            c.info.expired
                              ? 'bg-rose-500/15 text-rose-500'
                              : warnSoon
                              ? 'bg-amber-500/15 text-amber-600'
                              : 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                          }`}
                        >
                          {c.info.expired ? 'EXPIRED' : `${days}d`}
                        </span>
                      )}
                    </div>

                    <div className="text-[11px] font-mono text-[var(--text-muted)] cs-tonal p-2.5 truncate">
                      {isLocal && c.sourceCertPath ? `src: ${c.sourceCertPath}` : c.certPath}
                    </div>

                    {c.lastError && <p className="text-xs text-rose-500 font-mono">{c.lastError}</p>}

                    <div className="flex items-center justify-between gap-2 pt-1 flex-wrap">
                      <button
                        disabled={busy || !c.exists}
                        onClick={() => openApplyCert(c)}
                        className={`inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs font-semibold transition disabled:opacity-50 ${
                          isApplied
                            ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 hover:bg-emerald-500/25'
                            : 'bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white'
                        }`}
                      >
                        <Sparkles className="w-3.5 h-3.5" />
                        {isApplied
                          ? isWildcard
                            ? lang === 'zh'
                              ? '更换前缀'
                              : 'Change Prefix'
                            : lang === 'zh'
                            ? '重新应用'
                            : 'Re-apply'
                          : lang === 'zh'
                          ? '应用证书'
                          : 'Apply Cert'}
                      </button>
                      <div className="flex items-center gap-2">
                        {isLocal && (
                          <button
                            disabled={busy}
                            onClick={() => handleRenew(id, true)}
                            className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg text-xs font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
                          >
                            <FolderSync className="w-3.5 h-3.5" />
                            {lang === 'zh' ? '重新同步' : 'Sync'}
                          </button>
                        )}
                        {c.provider.startsWith('acme-') && (
                          <button
                            disabled={busy}
                            onClick={() => handleRenew(id, false)}
                            className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg text-xs font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
                          >
                            <RefreshCw className="w-3.5 h-3.5" />
                            {t('renewNow')}
                          </button>
                        )}
                        <button
                          onClick={() => handleDelete(id)}
                          className="p-1.5 rounded-lg bg-rose-500/10 text-rose-500 hover:bg-rose-500/20"
                          title={t('delete')}
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {/* Wildcard Prefix Apply Modal */}
          {applyModalCert && (
            <div className="fixed inset-0 z-50 bg-black/50 backdrop-blur-xs flex items-center justify-center p-4">
              <div className="cs-card w-full max-w-md p-6 space-y-4 text-xs">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-sm font-bold flex items-center gap-2">
                    <Globe className="w-4 h-4 text-[var(--accent)]" />
                    {lang === 'zh'
                      ? `应用泛域名证书 (*.${applyModalCert.info?.wildcardBase})`
                      : `Apply Wildcard Cert (*.${applyModalCert.info?.wildcardBase})`}
                  </h3>
                  <button
                    onClick={() => setApplyModalCert(null)}
                    className="p-1 rounded-lg hover:bg-[var(--bg-tonal)]"
                  >
                    <X className="w-4 h-4" />
                  </button>
                </div>

                <p className="text-[var(--text-secondary)]">
                  {lang === 'zh'
                    ? '请输入子域名前缀，应用后将同步切换面板 HTTPS、订阅域名及所有 TLS 节点。'
                    : 'Enter a subdomain prefix to apply across panel HTTPS, subscriptions, and TLS inbounds.'}
                </p>

                <div className="space-y-2">
                  <div className="flex items-center">
                    <input
                      autoFocus
                      className="cs-input font-mono !rounded-r-none"
                      placeholder={lang === 'zh' ? '如 jp、node、concord' : 'e.g. jp, node'}
                      value={wildcardPrefix}
                      onChange={(e) => setWildcardPrefix(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' && wildcardPrefix.trim() && !busy) {
                          void handleConfirmModalApply();
                        }
                      }}
                    />
                    <span className="px-3 py-2 rounded-r-xl border border-l-0 border-[var(--border-subtle)] bg-[var(--bg-tonal)] font-mono text-[var(--text-secondary)] shrink-0">
                      .{applyModalCert.info?.wildcardBase}
                    </span>
                  </div>
                  <div className="cs-tonal p-3 space-y-1 text-[11px]">
                    <div>
                      <span className="text-[var(--text-muted)]">
                        {lang === 'zh' ? '生效域名：' : 'Domain: '}
                      </span>
                      <span className="font-mono font-semibold">{modalPreviewDomain}</span>
                    </div>
                    {modalPreviewUrl && (
                      <div className="break-all">
                        <span className="text-[var(--text-muted)]">
                          {lang === 'zh' ? '面板地址：' : 'Panel URL: '}
                        </span>
                        <span className="font-mono font-semibold text-[var(--accent-text)]">
                          {modalPreviewUrl}
                        </span>
                      </div>
                    )}
                  </div>
                </div>

                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={applyToPanel}
                    onChange={(e) => setApplyToPanel(e.target.checked)}
                  />
                  <span>
                    {lang === 'zh'
                      ? '同时用于面板 HTTPS（切换后自动热重载）'
                      : 'Also use for panel HTTPS (hot-reloads automatically)'}
                  </span>
                </label>

                <div className="flex justify-end gap-2 pt-1">
                  <button
                    onClick={() => setApplyModalCert(null)}
                    className="px-4 py-2 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
                  >
                    {t('cancel')}
                  </button>
                  <button
                    disabled={busy || !wildcardPrefix.trim()}
                    onClick={() => void handleConfirmModalApply()}
                    className="inline-flex items-center gap-1.5 px-5 py-2 rounded-xl font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-50 text-white"
                  >
                    <Check className="w-3.5 h-3.5" />
                    {busy ? '...' : lang === 'zh' ? '应用证书' : 'Apply Cert'}
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      )}

      {/* TAB 2: Add Certificate */}
      {subTab === 'add' && (
        <div className="cs-card p-5 space-y-4">
          <div className="flex items-center justify-between flex-wrap gap-2">
            <h2 className="text-sm font-bold flex items-center gap-2">
              <Plus className="w-4 h-4 text-[var(--accent)]" />
              {lang === 'zh' ? '添加证书来源' : 'Add Certificate Source'}
            </h2>
            {(mode === 'acme-dns' || mode === 'acme-http' || mode === 'acme-ip') && (
              <span
                className={`text-xs px-2.5 py-1 rounded-full font-medium ${
                  acmeAvailable
                    ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                    : 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
                }`}
              >
                {acmeAvailable
                  ? lang === 'zh'
                    ? 'acme.sh 就绪（签发后自动续期）'
                    : 'acme.sh Ready (Auto-Renew Active)'
                  : lang === 'zh'
                  ? '未检测到 acme.sh（可执行 install.sh --acme 安装）'
                  : 'acme.sh not found (run install.sh --acme)'}
              </span>
            )}
          </div>

          <div className="flex flex-wrap gap-2 text-xs">
            {(
              [
                ['local-sync', lang === 'zh' ? '本机已有目录（1Panel / Nginx）' : 'Local Host Directory'],
                ['acme-ip', lang === 'zh' ? '纯 IP 免费证书 (Let’s Encrypt :80)' : 'Free IP Cert (Let’s Encrypt :80)'],
                ['acme-dns', lang === 'zh' ? 'ACME DNS-01（自动续期）' : 'ACME DNS-01 (Auto-Renew)'],
                ['acme-http', lang === 'zh' ? 'ACME HTTP-01 (:80 · 自动续期)' : 'ACME HTTP-01 (:80)'],
                ['self-signed', lang === 'zh' ? 'ECDSA 自签证书' : 'Self-Signed ECDSA'],
                ['manual', lang === 'zh' ? '手动粘贴 PEM' : 'Manual PEM'],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                onClick={() => {
                  setMode(k);
                  if (k === 'acme-ip' && !domain.trim()) {
                    const host = window.location.hostname.replace(/^\[|\]$/g, '');
                    if (/^(\d{1,3}\.){3}\d{1,3}$/.test(host) || host.includes(':')) {
                      setDomain(host);
                    }
                  }
                }}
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

          {mode === 'acme-ip' && (
            <div className="cs-tonal p-3.5 text-xs text-[var(--text-secondary)] space-y-1">
              <div className="font-semibold text-[var(--text-primary)]">
                {lang === 'zh'
                  ? '无域名免费正式 HTTPS（Let’s Encrypt shortlived IP 证书）'
                  : 'Free Trusted HTTPS Without a Domain (Let’s Encrypt Short-Lived IP Cert)'}
              </div>
              <p>
                {lang === 'zh'
                  ? '直接为公网 IPv4 / IPv6 签发浏览器与代理客户端均信任的正式证书（有效期约 6 天，后台每 6 小时检查并在剩余 ≤48 小时自动续期热重载）。需要服务器 TCP 80 端口空闲且云安全组已放行 80。'
                  : 'Issues a CA-trusted certificate directly for a public IPv4/IPv6 (~6-day validity, auto-renewed with 48h headroom and hot-reloaded). Requires TCP port 80 free and reachable from the Internet.'}
              </p>
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
            <label className="space-y-1">
              <span>
                {mode === 'acme-ip'
                  ? lang === 'zh'
                    ? '公网 IP 地址 (IPv4 / IPv6)'
                    : 'Public IP Address (IPv4 / IPv6)'
                  : mode === 'local-sync' || mode === 'manual'
                  ? lang === 'zh'
                    ? '证书标识 / 域名（可选，留空自动从证书识别；支持 *.example.com）'
                    : 'Certificate Domain (optional, auto-detected if blank; supports *.example.com)'
                  : lang === 'zh'
                  ? '域名 (FQDN，DNS-01 支持 *.example.com)'
                  : 'Domain (FQDN; *.example.com supported with DNS-01)'}
              </span>
              <input
                className="cs-input font-mono"
                placeholder={mode === 'acme-ip' ? '129.225.129.85' : 'example.com'}
                value={domain}
                onChange={(e) => setDomain(e.target.value)}
              />
            </label>

            {mode === 'acme-ip' && (
              <label className="space-y-1">
                <span>Email ({lang === 'zh' ? '可选' : 'Optional'})</span>
                <input
                  className="cs-input"
                  placeholder="admin@example.com"
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                />
              </label>
            )}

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

          <div className="flex items-center justify-between flex-wrap gap-2 pt-1">
            <p className="text-[11px] text-[var(--text-muted)]">
              {mode === 'local-sync'
                ? lang === 'zh'
                  ? '本地目录证书由宿主机外部程序负责续签，本面板不执行自动续期，仅自动检测源文件更新并同步给 Concord。'
                  : 'Externally managed local certs are synced when files change on disk; no ACME auto-renewal is performed.'
                : lang === 'zh'
                ? '证书文件以真实文件原子写入 Concord 数据目录，支持热重载；添加后可在「已有证书」中一键应用。'
                : 'Files are atomically written into Concord home dir for hot reload.'}
            </p>
            <button
              disabled={busy}
              onClick={handleCreate}
              className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
            >
              <Plus className="w-3.5 h-3.5" />
              {busy
                ? '...'
                : mode === 'local-sync'
                ? lang === 'zh'
                  ? '关联本地证书'
                  : 'Link Local Cert'
                : t('issueCert')}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
