import { useEffect, useState } from 'react';
import {
  Check,
  Copy,
  Edit3,
  Globe,
  Lock,
  Plus,
  Power,
  QrCode as QrIcon,
  RefreshCw,
  Shield,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import { api } from '../api';
import { QrCode } from '../components/QrCode';
import { useI18n } from '../i18n';
import type {
  CertView,
  ClientExport,
  FirewallActionResult,
  Inbound,
  ProtocolType,
} from '../types';

const PROTOCOL_BADGES: Record<ProtocolType, string> = {
  vless: 'bg-indigo-500/15 text-indigo-600 dark:text-indigo-300',
  hysteria2: 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-300',
  tuic: 'bg-sky-500/15 text-sky-600 dark:text-sky-300',
  anytls: 'bg-violet-500/15 text-violet-600 dark:text-violet-300',
  trojan: 'bg-amber-500/15 text-amber-600 dark:text-amber-300',
  shadowsocks: 'bg-cyan-500/15 text-cyan-600 dark:text-cyan-300',
  vmess: 'bg-fuchsia-500/15 text-fuchsia-600 dark:text-fuchsia-300',
  naive: 'bg-teal-500/15 text-teal-600 dark:text-teal-300',
};

function makeEmptyInbound(protocol: ProtocolType): Inbound {
  const now = new Date().toISOString();
  const base: Inbound = {
    id: '',
    name: `${protocol}-in`,
    remark: `${protocol.toUpperCase()}-Node`,
    protocol,
    enabled: true,
    ipFamily: 'ipv4',
    listen: '0.0.0.0',
    port: protocol === 'vless' ? '443' : protocol === 'hysteria2' ? '8443' : '2083',
    portHopping: '',
    publicHost: '',
    tlsDomain: '',
    tlsSni: '',
    tlsEnabled: ['hysteria2', 'tuic', 'anytls', 'trojan', 'naive'].includes(protocol),
    skipCertVerify: false,
    alpn: protocol === 'tuic' ? ['h3'] : [],
    transport: protocol === 'vmess' ? 'ws' : 'tcp',
    wsPath: '/ws',
    grpcServiceName: 'grpc',
    xhttpPath: '/xhttp',
    xhttpHost: '',
    xhttpMode: 'auto',
    reality:
      protocol === 'vless'
        ? {
            enabled: true,
            dest: 'www.apple.com:443',
            serverNames: ['www.apple.com'],
            privateKey: '',
            publicKey: '',
            shortIds: [],
            maxTimeDifference: 60000,
            fingerprint: 'chrome',
          }
        : null,
    cipher: protocol === 'shadowsocks' ? '2022-blake3-aes-128-gcm' : '',
    password: '',
    udp: true,
    shadowTls: null,
    obfs: 'none',
    obfsPassword: '',
    upMbps: '',
    downMbps: '',
    ignoreClientBandwidth: false,
    masquerade: protocol === 'hysteria2' ? 'https://www.bing.com' : '',
    congestionController: protocol === 'tuic' ? 'bbr' : '',
    bbrProfile: protocol === 'hysteria2' || protocol === 'tuic' ? 'standard' : '',
    paddingScheme: '',
    networks: protocol === 'naive' ? ['tcp'] : [],
    allowInsecure: false,
    users:
      protocol === 'shadowsocks'
        ? []
        : [
            {
              username: 'owner',
              uuid: '',
              password: '',
              flow: protocol === 'vless' ? 'xtls-rprx-vision' : '',
              alter_id: 0,
            },
          ],
    createdAt: now,
    updatedAt: now,
  };
  return base;
}

export function InboundsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [inbounds, setInbounds] = useState<Inbound[]>([]);
  const [certs, setCerts] = useState<CertView[]>([]);
  const [appliedCertDomain, setAppliedCertDomain] = useState('');
  const [appliedDomain, setAppliedDomain] = useState('');
  const [detectedIpv6, setDetectedIpv6] = useState('');
  const [editing, setEditing] = useState<Inbound | null>(null);
  const [isNew, setIsNew] = useState(false);
  const [alsoIpv6, setAlsoIpv6] = useState(false);
  const [ipv6Port, setIpv6Port] = useState('');
  const [ipv6Host, setIpv6Host] = useState('');
  const [saving, setSaving] = useState(false);
  const [shareModal, setShareModal] = useState<{ title: string; exports: ClientExport[] } | null>(
    null
  );
  const [fwNotice, setFwNotice] = useState<FirewallActionResult | null>(null);
  const [copiedKey, setCopiedKey] = useState('');

  const load = async () => {
    try {
      const [inbRes, certRes] = await Promise.all([api.listInbounds(), api.listCerts()]);
      setInbounds(inbRes.inbounds);
      setAppliedCertDomain(inbRes.appliedCertDomain || '');
      setAppliedDomain(inbRes.appliedDomain || '');
      setDetectedIpv6(inbRes.detectedIpv6 || '');
      setCerts(certRes.certs);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Load failed', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const openPreset = async (proto: ProtocolType) => {
    const draft = makeEmptyInbound(proto);
    const suffix = Math.floor(100 + Math.random() * 900);
    draft.name = `${proto}-${suffix}`;
    if (draft.tlsEnabled && !draft.reality?.enabled) {
      if (appliedCertDomain && appliedDomain) {
        const appliedCert = certs.find((c) => (c.id || c.domain) === appliedCertDomain);
        draft.tlsDomain = appliedCertDomain;
        draft.tlsSni = appliedDomain;
        draft.skipCertVerify = Boolean(appliedCert?.info?.isSelfSigned);
      } else if (certs.length > 0) {
        const first = certs[0];
        draft.tlsDomain = first.id || first.domain;
        draft.tlsSni =
          first.info?.sans?.find((s) => s && !s.startsWith('*.')) ||
          first.domain.replace(/^\*\./, '');
        draft.skipCertVerify = Boolean(first.info?.isSelfSigned);
      }
    }
    try {
      if (proto === 'vless') {
        const [kp, uid] = await Promise.all([api.genReality(), api.genUuid()]);
        draft.users[0].uuid = uid.uuid;
        draft.reality = {
          enabled: true,
          dest: 'www.apple.com:443',
          serverNames: ['www.apple.com'],
          privateKey: kp.privateKey,
          publicKey: kp.publicKey,
          shortIds: [kp.shortId],
          maxTimeDifference: 60000,
          fingerprint: 'chrome',
        };
      } else if (proto === 'tuic') {
        const [uid, pw] = await Promise.all([api.genUuid(), api.genPassword('', 20)]);
        draft.users[0].uuid = uid.uuid;
        draft.users[0].password = pw.password;
      } else if (proto === 'vmess') {
        const uid = await api.genUuid();
        draft.users[0].uuid = uid.uuid;
        draft.listen = '127.0.0.1';
        draft.remark = 'VMess-WS-Argo';
      } else if (proto === 'shadowsocks') {
        const pw = await api.genPassword('2022-blake3-aes-128-gcm');
        draft.password = pw.password;
      } else {
        const pw = await api.genPassword('', 24);
        draft.users[0].password = pw.password;
      }
    } catch {
      // allow manual entry if keygen fails
    }
    setAlsoIpv6(false);
    const basePortNum = parseInt(draft.port, 10);
    setIpv6Port(Number.isFinite(basePortNum) ? String(basePortNum + 1) : '');
    setIpv6Host(detectedIpv6);
    setIsNew(true);
    setEditing(draft);
  };

  const handleSave = async () => {
    if (!editing) return;
    setSaving(true);
    try {
      const res = isNew
        ? await api.createInbound(
            editing,
            alsoIpv6
              ? { alsoIpv6: true, ipv6Port: ipv6Port.trim(), ipv6Host: ipv6Host.trim() }
              : undefined
          )
        : await api.updateInbound(editing.id, editing);
      if (res.firewall && (res.firewall.opened.length > 0 || res.firewall.closed.length > 0)) {
        setFwNotice(res.firewall);
      }
      if (res.reloadError) {
        notify(`Saved, but core reload reported: ${res.reloadError}`, true);
      } else if (isNew && 'ipv6Inbound' in res && res.ipv6Inbound) {
        notify(
          lang === 'zh'
            ? `已同时创建 IPv4 与 IPv6 两个同协议节点并生效`
            : 'Created paired IPv4 & IPv6 inbounds and applied'
        );
      } else {
        notify(lang === 'zh' ? '入站已保存并生效' : 'Inbound saved & applied');
      }
      setEditing(null);
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Save failed', true);
    } finally {
      setSaving(false);
    }
  };

  const handleToggle = async (id: string) => {
    try {
      const res = await api.toggleInbound(id);
      if (res.firewall && (res.firewall.opened.length > 0 || res.firewall.closed.length > 0)) {
        setFwNotice(res.firewall);
      }
      if (res.reloadError) notify(res.reloadError, true);
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Toggle failed', true);
    }
  };

  const handleDelete = async (inb: Inbound) => {
    if (!window.confirm(lang === 'zh' ? `确认删除入站 ${inb.name}？` : `Delete ${inb.name}?`)) {
      return;
    }
    try {
      const res = await api.deleteInbound(inb.id);
      if (res.firewall && (res.firewall.opened.length > 0 || res.firewall.closed.length > 0)) {
        setFwNotice(res.firewall);
      }
      notify(lang === 'zh' ? '入站已删除' : 'Inbound deleted');
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Delete failed', true);
    }
  };

  const openShare = async (inb: Inbound) => {
    try {
      const res = await api.exportInbound(inb.id);
      setShareModal({ title: inb.remark || inb.name, exports: res.exports });
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Export failed', true);
    }
  };

  const copyText = (text: string, key: string) => {
    navigator.clipboard.writeText(text);
    setCopiedKey(key);
    setTimeout(() => setCopiedKey(''), 1500);
  };

  return (
    <div className="space-y-5">
      {/* Quick Presets Header */}
      <div className="cs-card p-5 space-y-3">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <div className="flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-[var(--accent)]" />
            <h2 className="text-sm font-bold">{t('quickPreset')}</h2>
          </div>
          <span className="text-xs text-[var(--text-muted)]">
            {lang === 'zh'
              ? '自动生成密钥/UUID，保存后执行 concord -t 校验、热重载并同步本机防火墙端口'
              : 'Auto-generates keys/UUID, validates with concord -t, hot-reloads, and updates host firewall rules'}
          </span>
        </div>
        <div className="flex flex-wrap gap-2">
          {(
            [
              ['vless', 'VLESS + Reality'],
              ['hysteria2', 'Hysteria2'],
              ['tuic', 'TUIC v5'],
              ['anytls', 'AnyTLS'],
              ['trojan', 'Trojan'],
              ['shadowsocks', 'Shadowsocks 2022'],
              ['vmess', 'VMess WS'],
              ['naive', 'NaiveProxy'],
            ] as Array<[ProtocolType, string]>
          ).map(([proto, label]) => (
            <button
              key={proto}
              onClick={() => openPreset(proto)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] transition"
            >
              <Plus className="w-3.5 h-3.5 text-[var(--accent)]" />
              {label}
            </button>
          ))}
        </div>
      </div>

      {/* Automatic Host Firewall Sync & Cloud Security Group Notice */}
      {fwNotice && (
        <div className="cs-card p-4 border-l-4 border-l-amber-500 flex items-start justify-between gap-3 text-xs">
          <div className="space-y-1">
            <div className="font-bold flex items-center gap-2">
              <Shield className="w-4 h-4 text-amber-500" />
              {lang === 'zh'
                ? `本机防火墙 (${fwNotice.backend}) 已自动更新`
                : `Host Firewall (${fwNotice.backend}) Updated`}
            </div>
            {fwNotice.opened.length > 0 && (
              <div className="font-mono text-emerald-600 dark:text-emerald-400">
                {lang === 'zh' ? '已自动放行：' : 'Opened: '}
                {fwNotice.opened.join(', ')}
              </div>
            )}
            {fwNotice.closed.length > 0 && (
              <div className="font-mono text-rose-600 dark:text-rose-400">
                {lang === 'zh' ? '已自动关闭：' : 'Closed: '}
                {fwNotice.closed.join(', ')}
              </div>
            )}
            {fwNotice.cloudHint && (
              <div className="text-[var(--text-secondary)]">
                {lang === 'zh'
                  ? '提示：如果服务器位于甲骨文 OCI、阿里云、腾讯云、AWS 等云平台，请记得在云控制台的安全列表 / 安全组中同步放行或关闭上述端口。'
                  : 'Note: If hosted on Oracle Cloud (OCI), AWS, Aliyun, etc., remember to allow or remove these ports in your cloud Security List / Security Group.'}
              </div>
            )}
          </div>
          <button
            onClick={() => setFwNotice(null)}
            className="p-1 rounded-lg hover:bg-[var(--bg-tonal)] shrink-0"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* Inbound List */}
      {inbounds.length === 0 ? (
        <div className="cs-card p-10 text-center space-y-2">
          <Shield className="w-10 h-10 mx-auto text-[var(--text-muted)] opacity-50" />
          <div className="font-semibold text-sm">{t('noInbounds')}</div>
          <p className="text-xs text-[var(--text-muted)]">{t('noInboundsHint')}</p>
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {inbounds.map((inb) => (
            <div
              key={inb.id}
              className={`cs-card p-5 flex flex-col justify-between gap-4 transition ${
                !inb.enabled ? 'opacity-65' : ''
              }`}
            >
              <div className="flex items-start justify-between gap-3">
                <div>
                  <div className="flex items-center gap-2 flex-wrap">
                    <span className="font-bold text-base">{inb.remark || inb.name}</span>
                    <span
                      className={`text-[11px] font-bold uppercase px-2 py-0.5 rounded-full ${PROTOCOL_BADGES[inb.protocol]}`}
                    >
                      {inb.protocol}
                      {inb.reality?.enabled ? ' · Reality' : ''}
                    </span>
                    <span
                      className={`text-[10px] font-bold uppercase px-2 py-0.5 rounded-full ${
                        inb.ipFamily === 'ipv6' || inb.listen.includes(':')
                          ? 'bg-sky-500/15 text-sky-600 dark:text-sky-300'
                          : 'bg-[var(--bg-tonal)] text-[var(--text-muted)]'
                      }`}
                    >
                      {inb.ipFamily === 'ipv6' || inb.listen.includes(':') ? 'IPv6' : 'IPv4'}
                    </span>
                  </div>
                  <div className="text-xs text-[var(--text-muted)] font-mono mt-1.5 space-x-2">
                    <span>
                      {inb.listen}:{inb.port}
                    </span>
                    {inb.portHopping && (
                      <span className="text-emerald-600 dark:text-emerald-400">
                        hop:{inb.portHopping}
                      </span>
                    )}
                    {(inb.tlsSni || inb.tlsDomain) && (
                      <span>SNI:{inb.tlsSni || inb.tlsDomain}</span>
                    )}
                    {inb.reality?.enabled && inb.reality.serverNames[0] && (
                      <span>SNI:{inb.reality.serverNames[0]}</span>
                    )}
                  </div>
                </div>
                <button
                  onClick={() => handleToggle(inb.id)}
                  title={inb.enabled ? t('enabled') : t('disabled')}
                  className={`p-2 rounded-xl transition ${
                    inb.enabled
                      ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                      : 'bg-[var(--bg-tonal)] text-[var(--text-muted)]'
                  }`}
                >
                  <Power className="w-4 h-4" />
                </button>
              </div>

              <div className="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)] gap-2">
                <span className="text-[11px] font-mono text-[var(--text-muted)]">
                  tag: {inb.name}
                  {inb.transport && inb.transport !== 'tcp' ? ` · ${inb.transport}` : ''}
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    onClick={() => openShare(inb)}
                    className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-semibold bg-[var(--accent-soft)] text-[var(--accent-text)] hover:opacity-90"
                  >
                    <QrIcon className="w-3.5 h-3.5" />
                    {t('shareAndQr')}
                  </button>
                  <button
                    onClick={() => {
                      setIsNew(false);
                      setEditing(structuredClone(inb));
                    }}
                    className="p-1.5 rounded-lg bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
                    title={t('edit')}
                  >
                    <Edit3 className="w-3.5 h-3.5" />
                  </button>
                  <button
                    onClick={() => handleDelete(inb)}
                    className="p-1.5 rounded-lg bg-rose-500/10 text-rose-500 hover:bg-rose-500/20"
                    title={t('delete')}
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Editor Modal */}
      {editing && (
        <div className="fixed inset-0 z-50 bg-black/50 backdrop-blur-xs flex items-center justify-center p-4">
          <div className="cs-card w-full max-w-2xl max-h-[90vh] overflow-y-auto p-6 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="text-base font-bold">
                {isNew ? t('addInbound') : t('edit')} ·{' '}
                <span className="uppercase text-[var(--accent-text)]">{editing.protocol}</span>
              </h3>
              <button onClick={() => setEditing(null)} className="p-1 rounded-lg hover:bg-[var(--bg-tonal)]">
                <X className="w-5 h-5" />
              </button>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
              <label className="space-y-1">
                <span className="text-[var(--text-secondary)] font-medium">Tag (name)</span>
                <input
                  className="cs-input font-mono"
                  value={editing.name}
                  onChange={(e) => setEditing({ ...editing, name: e.target.value })}
                />
              </label>
              <label className="space-y-1">
                <span className="text-[var(--text-secondary)] font-medium">
                  {lang === 'zh' ? '节点备注' : 'Remark'}
                </span>
                <input
                  className="cs-input"
                  value={editing.remark}
                  onChange={(e) => setEditing({ ...editing, remark: e.target.value })}
                />
              </label>
              <label className="space-y-1">
                <span className="text-[var(--text-secondary)] font-medium">
                  {lang === 'zh' ? '监听地址 (如 0.0.0.0 或 127.0.0.1)' : 'Listen IP'}
                </span>
                <input
                  className="cs-input font-mono"
                  value={editing.listen}
                  onChange={(e) => setEditing({ ...editing, listen: e.target.value })}
                />
              </label>
              <label className="space-y-1">
                <span className="text-[var(--text-secondary)] font-medium">
                  {lang === 'zh' ? '端口 (或范围)' : 'Port'}
                </span>
                <input
                  className="cs-input font-mono"
                  value={editing.port}
                  onChange={(e) => setEditing({ ...editing, port: e.target.value })}
                />
              </label>
              <label className="space-y-1 sm:col-span-2">
                <span className="text-[var(--text-secondary)] font-medium flex items-center gap-1.5">
                  {lang === 'zh'
                    ? '对外连接域名/IP（留空则使用全局公网地址）'
                    : 'External Host Override (optional)'}
                  {appliedDomain && editing.ipFamily !== 'ipv6' && (
                    <span className="inline-flex items-center gap-1 text-[10px] font-semibold px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400">
                      <Lock className="w-3 h-3" />
                      {lang === 'zh' ? '已由证书锁定' : 'Locked by Cert'}
                    </span>
                  )}
                </span>
                <input
                  className="cs-input font-mono disabled:opacity-70 disabled:cursor-not-allowed"
                  placeholder="node.example.com"
                  disabled={Boolean(appliedDomain) && editing.ipFamily !== 'ipv6'}
                  value={
                    appliedDomain && editing.ipFamily !== 'ipv6'
                      ? appliedDomain
                      : editing.publicHost
                  }
                  onChange={(e) => setEditing({ ...editing, publicHost: e.target.value })}
                />
              </label>
            </div>

            {/* IP Family / IPv6 Controls (Create & Edit) */}
            <div className="cs-tonal p-4 space-y-3 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="font-semibold flex items-center gap-1.5">
                  <Globe className="w-3.5 h-3.5 text-sky-500" />
                  {lang === 'zh' ? 'IP 协议族 / IPv6 设置' : 'IP Family / IPv6 Settings'}
                </div>
                <div className="inline-flex p-0.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] gap-0.5">
                  {(['ipv4', 'ipv6'] as const).map((fam) => {
                    const active = (editing.ipFamily || 'ipv4') === fam;
                    return (
                      <button
                        key={fam}
                        type="button"
                        onClick={() => {
                          if (fam === 'ipv6') {
                            setEditing({
                              ...editing,
                              ipFamily: 'ipv6',
                              listen:
                                editing.listen === '0.0.0.0' || !editing.listen.trim()
                                  ? '::'
                                  : editing.listen,
                              publicHost: editing.publicHost || detectedIpv6,
                            });
                          } else {
                            setEditing({
                              ...editing,
                              ipFamily: 'ipv4',
                              listen: editing.listen === '::' ? '0.0.0.0' : editing.listen,
                            });
                          }
                        }}
                        className={`px-2.5 py-1 rounded-md font-semibold transition ${
                          active
                            ? 'bg-[var(--accent)] text-white'
                            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                        }`}
                      >
                        {fam === 'ipv4' ? 'IPv4 (0.0.0.0)' : 'IPv6 (::)'}
                      </button>
                    );
                  })}
                </div>
              </div>

              <p className="text-[11px] text-[var(--text-muted)]">
                {lang === 'zh'
                  ? '提示：「设置 → 启用 IPv6」仅控制核心出站与订阅配置是否启用 IPv6；节点是否使用 IPv6 监听在此处按节点单独设置。'
                  : 'Note: "Settings → Enable IPv6" only controls core outbound & subscription YAML; set per-node IPv6 listening here.'}
              </p>

              {isNew && editing.ipFamily !== 'ipv6' ? (
                <>
                  <label className="inline-flex items-center gap-2 font-semibold cursor-pointer">
                    <input
                      type="checkbox"
                      checked={alsoIpv6}
                      onChange={(e) => {
                        const next = e.target.checked;
                        setAlsoIpv6(next);
                        if (next && !ipv6Port) {
                          const n = parseInt(editing.port, 10);
                          if (Number.isFinite(n)) setIpv6Port(String(n + 1));
                        }
                      }}
                    />
                    {lang === 'zh'
                      ? '同时启用 IPv6（额外创建一个同协议的 IPv6 节点）'
                      : 'Also enable IPv6 (create a paired IPv6 inbound with the same protocol)'}
                  </label>
                  {alsoIpv6 && (
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 pt-1">
                      <label className="space-y-1">
                        <span>{lang === 'zh' ? 'IPv6 节点监听端口（自动错开）' : 'IPv6 Listen Port'}</span>
                        <input
                          className="cs-input font-mono"
                          placeholder="自动分配"
                          value={ipv6Port}
                          onChange={(e) => setIpv6Port(e.target.value)}
                        />
                      </label>
                      <label className="space-y-1">
                        <span>
                          {lang === 'zh'
                            ? 'IPv6 对外连接地址（自动探测本机公网 IPv6）'
                            : 'IPv6 Public Address (auto-detected)'}
                        </span>
                        <input
                          className="cs-input font-mono"
                          placeholder={
                            detectedIpv6 || (lang === 'zh' ? '未检测到全局 IPv6，可手动填写' : 'Optional IPv6 address')
                          }
                          value={ipv6Host}
                          onChange={(e) => setIpv6Host(e.target.value)}
                        />
                      </label>
                    </div>
                  )}
                </>
              ) : (
                editing.ipFamily !== 'ipv6' && (
                  <div className="flex flex-wrap items-center justify-between gap-2 pt-1 border-t border-[var(--border-subtle)]">
                    <span className="text-[11px] text-[var(--text-secondary)]">
                      {lang === 'zh'
                        ? '希望保留 IPv4 节点的同时再加一个同协议 IPv6 节点？'
                        : 'Want to keep this IPv4 node and add a paired IPv6 node?'}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        const basePort = parseInt(editing.port, 10);
                        const nextPort = Number.isFinite(basePort) ? String(basePort + 1) : editing.port;
                        const cloned: Inbound = {
                          ...structuredClone(editing),
                          id: '',
                          name: `${editing.name}-v6`,
                          remark: editing.remark ? `${editing.remark}-IPv6` : `${editing.name}-IPv6`,
                          ipFamily: 'ipv6',
                          listen: '::',
                          port: nextPort,
                          portHopping: '',
                          publicHost: detectedIpv6,
                        };
                        setAlsoIpv6(false);
                        setIsNew(true);
                        setEditing(cloned);
                      }}
                      className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-semibold hover:bg-[var(--bg-tonal-hover)]"
                    >
                      <Plus className="w-3.5 h-3.5 text-sky-500" />
                      {lang === 'zh' ? '另建配对 IPv6 节点' : 'Clone as IPv6 Node'}
                    </button>
                  </div>
                )
              )}
            </div>

            {/* Protocol-specific credentials */}
            {editing.protocol === 'shadowsocks' ? (
              <div className="cs-tonal p-4 space-y-3 text-xs">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <label className="space-y-1">
                    <span className="font-medium">Cipher</span>
                    <select
                      className="cs-input font-mono"
                      value={editing.cipher}
                      onChange={(e) => setEditing({ ...editing, cipher: e.target.value })}
                    >
                      <option value="2022-blake3-aes-128-gcm">2022-blake3-aes-128-gcm</option>
                      <option value="2022-blake3-aes-256-gcm">2022-blake3-aes-256-gcm</option>
                      <option value="2022-blake3-chacha20-poly1305">2022-blake3-chacha20-poly1305</option>
                      <option value="aes-256-gcm">aes-256-gcm</option>
                      <option value="chacha20-ietf-poly1305">chacha20-ietf-poly1305</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-medium">Password / PSK</span>
                    <div className="flex gap-1.5">
                      <input
                        className="cs-input font-mono"
                        value={editing.password}
                        onChange={(e) => setEditing({ ...editing, password: e.target.value })}
                      />
                      <button
                        type="button"
                        onClick={async () => {
                          const r = await api.genPassword(editing.cipher);
                          setEditing({ ...editing, password: r.password });
                        }}
                        className="px-2.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
                      >
                        <RefreshCw className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </label>
                </div>
              </div>
            ) : (
              <div className="cs-tonal p-4 space-y-3 text-xs">
                <div className="font-semibold">
                  {lang === 'zh' ? '认证凭据（个人默认单用户）' : 'Credentials'}
                </div>
                {editing.users.map((u, idx) => (
                  <div key={idx} className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    {['vless', 'tuic', 'vmess'].includes(editing.protocol) && (
                      <label className="space-y-1 sm:col-span-2">
                        <span>UUID</span>
                        <div className="flex gap-1.5">
                          <input
                            className="cs-input font-mono"
                            value={u.uuid ?? ''}
                            onChange={(e) => {
                              const users = [...editing.users];
                              users[idx] = { ...u, uuid: e.target.value };
                              setEditing({ ...editing, users });
                            }}
                          />
                          <button
                            type="button"
                            onClick={async () => {
                              const r = await api.genUuid();
                              const users = [...editing.users];
                              users[idx] = { ...u, uuid: r.uuid };
                              setEditing({ ...editing, users });
                            }}
                            className="px-2.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
                          >
                            <RefreshCw className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </label>
                    )}
                    {['hysteria2', 'tuic', 'anytls', 'trojan', 'naive'].includes(
                      editing.protocol
                    ) && (
                      <label className="space-y-1 sm:col-span-2">
                        <span>Password</span>
                        <div className="flex gap-1.5">
                          <input
                            className="cs-input font-mono"
                            value={u.password ?? ''}
                            onChange={(e) => {
                              const users = [...editing.users];
                              users[idx] = { ...u, password: e.target.value };
                              setEditing({ ...editing, users });
                            }}
                          />
                          <button
                            type="button"
                            onClick={async () => {
                              const r = await api.genPassword('', 24);
                              const users = [...editing.users];
                              users[idx] = { ...u, password: r.password };
                              setEditing({ ...editing, users });
                            }}
                            className="px-2.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
                          >
                            <RefreshCw className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </label>
                    )}
                    {editing.protocol === 'vless' && (
                      <label className="space-y-1">
                        <span>Flow</span>
                        <select
                          className="cs-input font-mono"
                          value={u.flow ?? ''}
                          onChange={(e) => {
                            const users = [...editing.users];
                            users[idx] = { ...u, flow: e.target.value };
                            setEditing({ ...editing, users });
                          }}
                        >
                          <option value="xtls-rprx-vision">xtls-rprx-vision</option>
                          <option value="">(none / for WS/gRPC/XHTTP)</option>
                        </select>
                      </label>
                    )}
                  </div>
                ))}
              </div>
            )}

            {/* Reality Section for VLESS / Trojan */}
            {(editing.protocol === 'vless' || editing.protocol === 'trojan') && (
              <div className="cs-tonal p-4 space-y-3 text-xs">
                <div className="flex items-center justify-between">
                  <label className="inline-flex items-center gap-2 font-semibold">
                    <input
                      type="checkbox"
                      checked={Boolean(editing.reality?.enabled)}
                      onChange={async (e) => {
                        if (e.target.checked) {
                          const kp = await api.genReality();
                          setEditing({
                            ...editing,
                            tlsEnabled: false,
                            reality: {
                              enabled: true,
                              dest: 'www.apple.com:443',
                              serverNames: ['www.apple.com'],
                              privateKey: kp.privateKey,
                              publicKey: kp.publicKey,
                              shortIds: [kp.shortId],
                              maxTimeDifference: 60000,
                              fingerprint: 'chrome',
                            },
                          });
                        } else {
                          setEditing({ ...editing, reality: null, tlsEnabled: true });
                        }
                      }}
                    />
                    Reality (无需域名证书)
                  </label>
                  {editing.reality?.enabled && (
                    <button
                      type="button"
                      onClick={async () => {
                        const kp = await api.genReality();
                        setEditing({
                          ...editing,
                          reality: {
                            ...editing.reality!,
                            privateKey: kp.privateKey,
                            publicKey: kp.publicKey,
                            shortIds: [kp.shortId],
                          },
                        });
                      }}
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--bg-surface)] font-semibold"
                    >
                      <RefreshCw className="w-3 h-3" />
                      {lang === 'zh' ? '重新生成密钥对' : 'Regen Keypair'}
                    </button>
                  )}
                </div>

                {editing.reality?.enabled && (
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    <label className="space-y-1">
                      <span>Dest (伪装目标)</span>
                      <input
                        className="cs-input font-mono"
                        value={editing.reality.dest}
                        onChange={(e) =>
                          setEditing({
                            ...editing,
                            reality: {
                              ...editing.reality!,
                              dest: e.target.value,
                              serverNames: [e.target.value.split(':')[0]],
                            },
                          })
                        }
                      />
                    </label>
                    <label className="space-y-1">
                      <span>Short ID</span>
                      <input
                        className="cs-input font-mono"
                        value={editing.reality.shortIds.join(',')}
                        onChange={(e) =>
                          setEditing({
                            ...editing,
                            reality: {
                              ...editing.reality!,
                              shortIds: e.target.value
                                .split(',')
                                .map((s) => s.trim())
                                .filter(Boolean),
                            },
                          })
                        }
                      />
                    </label>
                    <label className="space-y-1 sm:col-span-2">
                      <span>Private Key (X25519)</span>
                      <input
                        className="cs-input font-mono"
                        value={editing.reality.privateKey}
                        onChange={(e) =>
                          setEditing({
                            ...editing,
                            reality: { ...editing.reality!, privateKey: e.target.value },
                          })
                        }
                      />
                    </label>
                    <label className="space-y-1 sm:col-span-2">
                      <span>Public Key (Client pbk)</span>
                      <input
                        className="cs-input font-mono"
                        value={editing.reality.publicKey}
                        readOnly
                      />
                    </label>
                  </div>
                )}
              </div>
            )}

            {/* TLS Certificate Selector */}
            {!editing.reality?.enabled && editing.protocol !== 'shadowsocks' && (
              <div className="cs-tonal p-4 space-y-3 text-xs">
                <div className="flex items-center justify-between flex-wrap gap-2">
                  <label className="inline-flex items-center gap-2 font-semibold">
                    <input
                      type="checkbox"
                      checked={editing.tlsEnabled}
                      disabled={Boolean(appliedDomain) && ['hysteria2', 'tuic', 'anytls', 'naive'].includes(editing.protocol)}
                      onChange={(e) => setEditing({ ...editing, tlsEnabled: e.target.checked })}
                    />
                    TLS Certificate
                    {appliedDomain && appliedCertDomain && (
                      <span className="inline-flex items-center gap-1 text-[10px] font-semibold px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400">
                        <Lock className="w-3 h-3" />
                        {lang === 'zh' ? '已一键应用锁定' : 'Locked'}
                      </span>
                    )}
                  </label>
                  <label className="inline-flex items-center gap-1.5 text-[var(--text-muted)]">
                    <input
                      type="checkbox"
                      disabled={Boolean(appliedDomain && appliedCertDomain)}
                      checked={editing.skipCertVerify}
                      onChange={(e) =>
                        setEditing({ ...editing, skipCertVerify: e.target.checked })
                      }
                    />
                    skip-cert-verify (自签证书)
                  </label>
                </div>
                {editing.tlsEnabled &&
                  (appliedDomain && appliedCertDomain ? (
                    <div className="cs-input font-mono bg-[var(--bg-surface)] opacity-80 flex items-center justify-between gap-2">
                      <span className="truncate">
                        SNI: {appliedDomain} ({lang === 'zh' ? '证书' : 'cert'}: {appliedCertDomain})
                      </span>
                      <Lock className="w-3.5 h-3.5 text-emerald-500 shrink-0" />
                    </div>
                  ) : (
                    <select
                      className="cs-input font-mono"
                      value={editing.tlsDomain}
                      onChange={(e) => {
                        const val = e.target.value;
                        const picked = certs.find((c) => (c.id || c.domain) === val);
                        const nextSni = picked
                          ? picked.info?.sans?.find((s) => s && !s.startsWith('*.')) ||
                            picked.domain.replace(/^\*\./, '')
                          : '';
                        setEditing({
                          ...editing,
                          tlsDomain: val,
                          tlsSni: nextSni,
                          skipCertVerify: picked ? Boolean(picked.info?.isSelfSigned) : editing.skipCertVerify,
                        });
                      }}
                    >
                      <option value="">
                        {lang === 'zh'
                          ? '-- 选择托管证书（或留空让 QUIC 自动临时自签）--'
                          : '-- Select Managed Cert (or empty for auto self-signed on QUIC) --'}
                      </option>
                      {certs.map((c) => {
                        const cid = c.id || c.domain;
                        return (
                          <option key={cid} value={cid}>
                            {c.domain}
                            {cid !== c.domain ? ` (#${cid})` : ''} ({c.provider}
                            {c.info ? `, ${c.info.daysRemaining}d` : ''})
                          </option>
                        );
                      })}
                    </select>
                  ))}
              </div>
            )}

            {/* Hysteria2 / TUIC QUIC Tuning & Port Hopping */}
            {(editing.protocol === 'hysteria2' || editing.protocol === 'tuic') && (
              <div className="cs-tonal p-4 grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
                <label className="space-y-1">
                  <span>{lang === 'zh' ? 'UDP 端口跳跃范围（可选）' : 'UDP Port Hopping'}</span>
                  <input
                    className="cs-input font-mono"
                    placeholder="20000-20050"
                    value={editing.portHopping}
                    onChange={(e) => setEditing({ ...editing, portHopping: e.target.value })}
                  />
                </label>
                <label className="space-y-1">
                  <span>BBR Profile</span>
                  <select
                    className="cs-input font-mono"
                    value={editing.bbrProfile}
                    onChange={(e) => setEditing({ ...editing, bbrProfile: e.target.value })}
                  >
                    <option value="standard">standard</option>
                    <option value="conservative">conservative</option>
                    <option value="aggressive">aggressive</option>
                  </select>
                </label>
                {editing.protocol === 'hysteria2' && (
                  <>
                    <label className="space-y-1">
                      <span>Obfs</span>
                      <select
                        className="cs-input font-mono"
                        value={editing.obfs}
                        onChange={(e) => setEditing({ ...editing, obfs: e.target.value })}
                      >
                        <option value="none">none</option>
                        <option value="salamander">salamander</option>
                        <option value="gecko">gecko</option>
                      </select>
                    </label>
                    {editing.obfs !== 'none' && (
                      <label className="space-y-1">
                        <span>Obfs Password</span>
                        <input
                          className="cs-input font-mono"
                          value={editing.obfsPassword}
                          onChange={(e) => setEditing({ ...editing, obfsPassword: e.target.value })}
                        />
                      </label>
                    )}
                    <label className="space-y-1 sm:col-span-2">
                      <span>Masquerade URL (反代伪装站)</span>
                      <input
                        className="cs-input font-mono"
                        placeholder="https://www.bing.com"
                        value={editing.masquerade}
                        onChange={(e) => setEditing({ ...editing, masquerade: e.target.value })}
                      />
                    </label>
                  </>
                )}
              </div>
            )}

            {/* Transport for VLESS / VMess / Trojan */}
            {['vless', 'vmess', 'trojan'].includes(editing.protocol) && (
              <div className="cs-tonal p-4 grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
                <label className="space-y-1">
                  <span>Transport</span>
                  <select
                    className="cs-input font-mono"
                    value={editing.transport}
                    onChange={(e) => setEditing({ ...editing, transport: e.target.value })}
                  >
                    <option value="tcp">tcp (raw)</option>
                    <option value="ws">ws (WebSocket)</option>
                    <option value="grpc">grpc</option>
                    {editing.protocol === 'vless' && <option value="xhttp">xhttp</option>}
                  </select>
                </label>
                {editing.transport === 'ws' && (
                  <label className="space-y-1">
                    <span>WS Path</span>
                    <input
                      className="cs-input font-mono"
                      value={editing.wsPath}
                      onChange={(e) => setEditing({ ...editing, wsPath: e.target.value })}
                    />
                  </label>
                )}
                {editing.transport === 'grpc' && (
                  <label className="space-y-1">
                    <span>gRPC Service Name</span>
                    <input
                      className="cs-input font-mono"
                      value={editing.grpcServiceName}
                      onChange={(e) => setEditing({ ...editing, grpcServiceName: e.target.value })}
                    />
                  </label>
                )}
                {editing.transport === 'xhttp' && (
                  <label className="space-y-1">
                    <span>XHTTP Path</span>
                    <input
                      className="cs-input font-mono"
                      value={editing.xhttpPath}
                      onChange={(e) => setEditing({ ...editing, xhttpPath: e.target.value })}
                    />
                  </label>
                )}
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2">
              <button
                onClick={() => setEditing(null)}
                className="px-4 py-2 rounded-xl text-xs font-semibold bg-[var(--bg-tonal)]"
              >
                {t('cancel')}
              </button>
              <button
                disabled={saving}
                onClick={handleSave}
                className="px-5 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
              >
                {saving ? '...' : t('save')}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Share / QR Modal */}
      {shareModal && (
        <div className="fixed inset-0 z-50 bg-black/50 backdrop-blur-xs flex items-center justify-center p-4">
          <div className="cs-card w-full max-w-xl max-h-[90vh] overflow-y-auto p-6 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="text-base font-bold">{shareModal.title}</h3>
              <button
                onClick={() => setShareModal(null)}
                className="p-1 rounded-lg hover:bg-[var(--bg-tonal)]"
              >
                <X className="w-5 h-5" />
              </button>
            </div>
            {shareModal.exports.map((ex, i) => (
              <div key={i} className="space-y-4">
                <div className="flex justify-center">
                  <QrCode value={ex.uri} />
                </div>
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-semibold">Share URI</span>
                    <button
                      onClick={() => copyText(ex.uri, `uri-${i}`)}
                      className="inline-flex items-center gap-1 text-[var(--accent-text)] font-semibold"
                    >
                      {copiedKey === `uri-${i}` ? (
                        <Check className="w-3.5 h-3.5" />
                      ) : (
                        <Copy className="w-3.5 h-3.5" />
                      )}
                      {copiedKey === `uri-${i}` ? t('copied') : t('copy')}
                    </button>
                  </div>
                  <pre className="cs-tonal p-3 text-[11px] font-mono break-all whitespace-pre-wrap select-all">
                    {ex.uri}
                  </pre>
                </div>
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-semibold">Concord / FlClash / Mihomo YAML</span>
                    <button
                      onClick={() => copyText(ex.clashYaml, `yaml-${i}`)}
                      className="inline-flex items-center gap-1 text-[var(--accent-text)] font-semibold"
                    >
                      {copiedKey === `yaml-${i}` ? (
                        <Check className="w-3.5 h-3.5" />
                      ) : (
                        <Copy className="w-3.5 h-3.5" />
                      )}
                      {copiedKey === `yaml-${i}` ? t('copied') : t('copy')}
                    </button>
                  </div>
                  <pre className="cs-tonal p-3 text-[11px] font-mono overflow-x-auto select-all">
                    {ex.clashYaml}
                  </pre>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
