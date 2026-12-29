import { useEffect, useState } from 'react';
import {
  Award,
  Check,
  CheckCircle2,
  FolderSync,
  Globe,
  Lock,
  Plus,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Trash2,
  Unlock,
} from 'lucide-react';
import { api } from '../api';
import { useI18n } from '../i18n';
import type { CertView } from '../types';

export function CertsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [subTab, setSubTab] = useState<'existing' | 'add'>('existing');
  const [certs, setCerts] = useState<CertView[]>([]);
  const [acmeAvailable, setAcmeAvailable] = useState(false);
  const [appliedCertDomain, setAppliedCertDomain] = useState('');
  const [appliedDomain, setAppliedDomain] = useState('');
  const [selectedId, setSelectedId] = useState('');
  const [wildcardPrefix, setWildcardPrefix] = useState('');
  const [applyToPanel, setApplyToPanel] = useState(true);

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

  const load = async (selectAfter?: string) => {
    try {
      const res = await api.listCerts();
      setCerts(res.certs);
      setAcmeAvailable(res.acmeAvailable);
      setAppliedCertDomain(res.appliedCertDomain || '');
      setAppliedDomain(res.appliedDomain || '');

      const certKey = (c: CertView) => c.id || c.domain;
      const desired = selectAfter || selectedId || res.appliedCertDomain || (res.certs[0] ? certKey(res.certs[0]) : '');
      if (desired && res.certs.some((c) => certKey(c) === desired)) {
        setSelectedId(desired);
      } else {
        setSelectedId(res.certs[0] ? certKey(res.certs[0]) : '');
      }
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed to list certs', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const certKey = (c: CertView) => c.id || c.domain;
  const selectedCert = certs.find((c) => certKey(c) === selectedId) ?? null;
  const selectedIsWildcard = Boolean(selectedCert?.info?.isWildcard && selectedCert.info.wildcardBase);
  const selectedPreviewDomain = selectedCert
    ? selectedIsWildcard
      ? wildcardPrefix.trim()
        ? `${wildcardPrefix.trim().toLowerCase()}.${selectedCert.info!.wildcardBase}`
        : `<prefix>.${selectedCert.info!.wildcardBase}`
      : selectedCert.info?.sans?.find((s) => s && !s.startsWith('*.')) || selectedCert.domain.replace(/^\*\./, '')
    : '';

  const handleSelectCert = (c: CertView) => {
    const id = certKey(c);
    setSelectedId(id);
    // If selecting the currently applied wildcard cert, prefill its current prefix
    if (
      id === appliedCertDomain &&
      c.info?.isWildcard &&
      c.info.wildcardBase &&
      appliedDomain.endsWith(`.${c.info.wildcardBase}`)
    ) {
      setWildcardPrefix(appliedDomain.slice(0, -(c.info.wildcardBase.length + 1)));
    } else {
      setWildcardPrefix('');
    }
  };

  const handleCreate = async () => {
    const cleanDomain = domain.trim();
    if (!cleanDomain && mode !== 'local-sync' && mode !== 'manual') {
      notify(lang === 'zh' ? '请填写证书标识或域名' : 'Domain is required', true);
      return;
    }
    setBusy(true);
    try {
      let createdId = cleanDomain;
      if (mode === 'self-signed') {
        const res = await api.createSelfSigned(cleanDomain);
        createdId = res.cert.id || res.cert.domain;
      } else if (mode === 'local-sync') {
        const res = await api.linkLocalCert({
          domain: cleanDomain,
          sourceCertPath: sourceCertPath.trim(),
          sourceKeyPath: sourceKeyPath.trim(),
        });
        createdId = res.cert.id || res.cert.domain;
      } else if (mode === 'manual') {
        const res = await api.saveManualCert({ domain: cleanDomain, certPem, keyPem });
        createdId = res.cert.id || res.cert.domain;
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
        const res = await api.issueAcme({
          domain: cleanDomain,
          mode: mode === 'acme-ip' ? 'acme-http' : mode,
          email: email.trim(),
          dnsProvider: mode === 'acme-dns' ? dnsProvider.trim() : '',
          dnsEnv,
          ca: mode === 'acme-ip' ? 'letsencrypt' : ca,
          autoRenew: true,
        });
        createdId = res.cert.id || res.cert.domain;
      }
      notify(
        lang === 'zh'
          ? '证书已添加并写入 Concord 目录（不会覆盖已有证书），可在「已有证书」中一键应用'
          : 'Certificate added without overwriting existing ones; apply it from Existing Certificates'
      );
      setDomain('');
      setSourceCertPath('');
      setSourceKeyPath('');
      setCertPem('');
      setKeyPem('');
      setSubTab('existing');
      await load(createdId);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Certificate operation failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleApply = async () => {
    if (!selectedCert) return;
    if (selectedIsWildcard && !wildcardPrefix.trim()) {
      notify(
        lang === 'zh'
          ? '泛域名证书必须输入子域名前缀（例如 jp、node）'
          : 'Subdomain prefix is required for wildcard certificates',
        true
      );
      return;
    }
    setBusy(true);
    try {
      const id = certKey(selectedCert);
      const res = await api.applyCert(id, selectedIsWildcard ? wildcardPrefix.trim() : '', applyToPanel);
      notify(
        lang === 'zh'
          ? `已一键应用域名 ${res.appliedDomain}（同步更新 ${res.updatedInbounds} 个节点，全站域名已锁定）`
          : `Applied ${res.appliedDomain} across panel, subscriptions, and ${res.updatedInbounds} inbounds`
      );
      await load(id);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Apply failed', true);
    } finally {
      setBusy(false);
    }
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
            <div className="cs-card p-4 border-l-4 border-l-emerald-500 flex flex-col sm:flex-row sm:items-center justify-between gap-3 text-xs">
              <div className="space-y-1">
                <div className="font-bold flex items-center gap-2 text-emerald-700 dark:text-emerald-400">
                  <Lock className="w-4 h-4" />
                  {lang === 'zh'
                    ? `全站已绑定证书域名：${appliedDomain}`
                    : `Global Applied Domain: ${appliedDomain}`}
                </div>
                <p className="text-[var(--text-secondary)]">
                  {lang === 'zh'
                    ? `来源证书 ${appliedCertDomain}。面板对外域名、订阅链接及需要证书的节点已自动填入该域名并锁定，避免各处手动修改导致不一致。`
                    : `Using cert ${appliedCertDomain}. Public host, subscriptions, and TLS inbounds are locked to this domain.`}
                </p>
              </div>
              <button
                disabled={busy}
                onClick={handleUnapply}
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] shrink-0"
              >
                <Unlock className="w-3.5 h-3.5" />
                {lang === 'zh' ? '解除应用' : 'Unapply'}
              </button>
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
            <>
              {/* Selectable Cert Grid */}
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
                  const isSelected = id === selectedId;
                  const isApplied = id === appliedCertDomain && Boolean(appliedDomain);
                  const isLocal = c.provider === 'local-sync';
                  const isWildcard = Boolean(c.info?.isWildcard);

                  return (
                    <div
                      key={id}
                      onClick={() => handleSelectCert(c)}
                      className={`cs-card p-5 space-y-3 cursor-pointer transition border-2 ${
                        isSelected
                          ? 'border-[var(--accent)]'
                          : 'border-transparent hover:border-[var(--border-subtle)]'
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

                      <div
                        className="flex items-center justify-between gap-2 pt-1"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <span className="text-[11px] text-[var(--text-muted)]">
                          {isSelected
                            ? lang === 'zh'
                              ? '已选中（下方可一键应用）'
                              : 'Selected'
                            : lang === 'zh'
                            ? '点击卡片选中'
                            : 'Click to select'}
                        </span>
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

              {/* One-Click Apply Selected Certificate Panel */}
              {selectedCert && (
                <div className="cs-card p-5 space-y-4 text-xs">
                  <div className="flex items-center justify-between flex-wrap gap-2">
                    <h3 className="text-sm font-bold flex items-center gap-2">
                      <Sparkles className="w-4 h-4 text-[var(--accent)]" />
                      {lang === 'zh' ? '一键应用证书与域名' : 'One-Click Apply Certificate & Domain'}
                    </h3>
                    <span className="font-mono text-[11px] px-2.5 py-1 rounded-full bg-[var(--bg-tonal)]">
                      {selectedCert.domain}
                      {certKey(selectedCert) !== selectedCert.domain ? ` (#${certKey(selectedCert)})` : ''}
                    </span>
                  </div>

                  <p className="text-[var(--text-secondary)] leading-relaxed">
                    {lang === 'zh'
                      ? '点击「一键应用」后，将自动把对应域名填入面板公网域名、订阅链接以及所有需要 TLS 证书的节点，并锁定各处域名输入框（不再允许零散手改）。'
                      : 'Automatically fills the domain into panel public host, subscription URLs, and all TLS inbounds, locking manual domain edits across the UI.'}
                  </p>

                  <label className="flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={applyToPanel}
                      onChange={(e) => setApplyToPanel(e.target.checked)}
                    />
                    <span>
                      {lang === 'zh'
                        ? '同时用于面板 HTTPS（反代模式下自动忽略）'
                        : 'Also use for panel HTTPS (ignored behind a reverse proxy)'}
                    </span>
                  </label>

                  {selectedIsWildcard ? (
                    <div className="cs-tonal p-4 space-y-2.5">
                      <div className="font-semibold flex items-center gap-1.5">
                        <Globe className="w-3.5 h-3.5 text-[var(--accent)]" />
                        {lang === 'zh'
                          ? `泛域名证书 (*.${selectedCert.info?.wildcardBase}) — 请输入子域名前缀`
                          : `Wildcard Certificate (*.${selectedCert.info?.wildcardBase}) — Enter Subdomain Prefix`}
                      </div>
                      <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-2">
                        <div className="flex items-center flex-1">
                          <input
                            className="cs-input font-mono !rounded-r-none"
                            placeholder={lang === 'zh' ? '如 jp、node、concord' : 'e.g. jp, node'}
                            value={wildcardPrefix}
                            onChange={(e) => setWildcardPrefix(e.target.value)}
                          />
                          <span className="px-3 py-2 rounded-r-xl border border-l-0 border-[var(--border-subtle)] bg-[var(--bg-surface)] font-mono text-[var(--text-secondary)] shrink-0">
                            .{selectedCert.info?.wildcardBase}
                          </span>
                        </div>
                        <button
                          disabled={busy || !wildcardPrefix.trim()}
                          onClick={handleApply}
                          className="inline-flex items-center justify-center gap-1.5 px-5 py-2 rounded-xl font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-50 text-white shrink-0"
                        >
                          <Check className="w-3.5 h-3.5" />
                          {busy ? '...' : lang === 'zh' ? '一键应用' : 'Apply Globally'}
                        </button>
                      </div>
                      <div className="text-[11px] text-[var(--text-muted)] font-mono">
                        {lang === 'zh' ? '生效域名预览：' : 'Effective domain: '}
                        <strong className="text-[var(--text-primary)]">{selectedPreviewDomain}</strong>
                      </div>
                    </div>
                  ) : (
                    <div className="cs-tonal p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                      <div className="space-y-0.5">
                        <div className="text-[var(--text-muted)]">
                          {lang === 'zh' ? '将统一应用以下域名' : 'Target domain to apply'}
                        </div>
                        <div className="font-mono font-bold text-sm">{selectedPreviewDomain}</div>
                      </div>
                      <button
                        disabled={busy}
                        onClick={handleApply}
                        className="inline-flex items-center justify-center gap-1.5 px-5 py-2 rounded-xl font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-50 text-white shrink-0"
                      >
                        <Check className="w-3.5 h-3.5" />
                        {busy ? '...' : lang === 'zh' ? '一键应用' : 'Apply Globally'}
                      </button>
                    </div>
                  )}
                </div>
              )}
            </>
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
