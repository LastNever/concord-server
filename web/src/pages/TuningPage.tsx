import { useEffect, useState } from 'react';
import { Check, Copy, Flame, Gauge, Network, ShieldCheck } from 'lucide-react';
import { api, formatBytes } from '../api';
import { useI18n } from '../i18n';
import type { FirewallGuide, OverviewResponse } from '../types';

export function TuningPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [ov, setOv] = useState<OverviewResponse | null>(null);
  const [fw, setFw] = useState<FirewallGuide | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState('');

  const load = async () => {
    try {
      const [o, f] = await Promise.all([api.overview(), api.firewall()]);
      setOv(o);
      setFw(f);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Load failed', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const handleBbr = async () => {
    setBusy(true);
    try {
      await api.applyBbr();
      notify(lang === 'zh' ? 'BBR + FQ + QUIC 内核优化已生效' : 'BBR + FQ + QUIC tuning applied');
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed', true);
    } finally {
      setBusy(false);
    }
  };

  const handleApplyHop = async () => {
    setBusy(true);
    try {
      const res = await api.applyPortHopping();
      notify(
        res.applied.length > 0
          ? `Applied ${res.applied.length} NAT rules`
          : lang === 'zh'
          ? '端口跳跃规则已存在，无需重复添加'
          : 'Port hopping rules already present'
      );
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed', true);
    } finally {
      setBusy(false);
    }
  };

  const copyCmds = (lines: string[], key: string) => {
    navigator.clipboard.writeText(lines.join('\n'));
    setCopied(key);
    setTimeout(() => setCopied(''), 1500);
  };

  const tuning = ov?.system.tuning;

  return (
    <div className="space-y-5">
      {/* BBR & Kernel Network Tuning */}
      <div className="cs-card p-5 space-y-4">
        <div className="flex items-center justify-between flex-wrap gap-3">
          <div>
            <h2 className="text-sm font-bold flex items-center gap-2">
              <Gauge className="w-4 h-4 text-emerald-500" />
              {lang === 'zh' ? 'BBR 加速与 QUIC UDP 缓冲区调优' : 'BBR & QUIC UDP Buffer Tuning'}
            </h2>
            <p className="text-xs text-[var(--text-muted)] mt-1">
              {lang === 'zh'
                ? '根据主机内存自动分级配置（512MB 小内存安全上限 8 MiB），兼顾 Hysteria2 / TUIC 高吞吐与零 OOM 风险。'
                : 'Auto-scales rmem_max/wmem_max based on VPS RAM (8 MiB cap on 512MB VPS) for fast QUIC without OOM risk.'}
            </p>
          </div>
          <button
            disabled={busy || !tuning?.canModifySysctl}
            onClick={handleBbr}
            className="px-4 py-2 rounded-xl text-xs font-semibold bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white transition"
          >
            {busy ? '...' : t('applyBbr')}
          </button>
        </div>

        {tuning && (
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
            <div className="cs-tonal p-3.5">
              <div className="text-[var(--text-muted)]">Congestion</div>
              <div className="text-base font-bold font-mono mt-1">{tuning.congestionControl}</div>
            </div>
            <div className="cs-tonal p-3.5">
              <div className="text-[var(--text-muted)]">Default Qdisc</div>
              <div className="text-base font-bold font-mono mt-1">{tuning.defaultQdisc}</div>
            </div>
            <div className="cs-tonal p-3.5">
              <div className="text-[var(--text-muted)]">rmem / wmem Max</div>
              <div className="text-base font-bold font-mono mt-1">
                {formatBytes(tuning.rmemMax)} / {formatBytes(tuning.wmemMax)}
              </div>
            </div>
            <div className="cs-tonal p-3.5">
              <div className="text-[var(--text-muted)]">TCP Fast Open</div>
              <div className="text-base font-bold font-mono mt-1">{tuning.tcpFastopen}</div>
            </div>
          </div>
        )}
      </div>

      {/* Port Audit & Firewall Hygiene */}
      {fw && (
        <div className="cs-card p-5 space-y-4">
          <div className="flex items-center justify-between flex-wrap gap-2">
            <h3 className="text-sm font-bold flex items-center gap-2">
              <ShieldCheck className="w-4 h-4 text-[var(--accent)]" />
              {lang === 'zh' ? '最小暴露面端口审计与防火墙命令' : 'Minimal-Exposure Port Audit'}
            </h3>
            {fw.portHoppingCommands.length > 0 && (
              <button
                disabled={busy}
                onClick={handleApplyHop}
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold bg-[var(--accent)] text-white"
              >
                <Flame className="w-3.5 h-3.5" />
                {lang === 'zh' ? '立即应用 UDP 端口跳跃 NAT' : 'Apply UDP Port Hopping NAT'}
              </button>
            )}
          </div>

          <div className="overflow-x-auto">
            <table className="w-full text-xs text-left">
              <thead className="text-[var(--text-muted)] border-b border-[var(--border-subtle)]">
                <tr>
                  <th className="py-2 pr-3">Service</th>
                  <th className="py-2 pr-3">Protocol</th>
                  <th className="py-2 pr-3">Listen</th>
                  <th className="py-2 pr-3">Port</th>
                  <th className="py-2 pr-3">Hopping</th>
                  <th className="py-2">Exposure</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)] font-mono">
                {fw.ports.map((p, idx) => (
                  <tr key={idx}>
                    <td className="py-2.5 pr-3 font-sans font-medium">{p.name}</td>
                    <td className="py-2.5 pr-3 uppercase">{p.l4Proto}</td>
                    <td className="py-2.5 pr-3">{p.listen}</td>
                    <td className="py-2.5 pr-3">{p.port}</td>
                    <td className="py-2.5 pr-3 text-emerald-500">{p.portHopping || '—'}</td>
                    <td className="py-2.5">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[11px] font-sans font-semibold ${
                          p.exposed
                            ? 'bg-sky-500/15 text-sky-600 dark:text-sky-400'
                            : 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                        }`}
                      >
                        {p.exposed ? 'Public' : 'Loopback Only'}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 pt-1">
            {[
              { key: 'ufw', title: 'UFW Allowlist', lines: fw.ufwCommands },
              { key: 'iptables', title: 'iptables Allowlist', lines: fw.iptablesCommands },
              ...(fw.portHoppingCommands.length > 0
                ? [
                    {
                      key: 'hop',
                      title: 'UDP Port Hopping (NAT PREROUTING)',
                      lines: fw.portHoppingCommands,
                    },
                  ]
                : []),
            ].map((block) => (
              <div key={block.key} className="space-y-1.5">
                <div className="flex items-center justify-between text-xs">
                  <span className="font-semibold flex items-center gap-1.5">
                    <Network className="w-3.5 h-3.5 text-[var(--accent)]" />
                    {block.title}
                  </span>
                  <button
                    onClick={() => copyCmds(block.lines, block.key)}
                    className="inline-flex items-center gap-1 text-[var(--accent-text)] font-semibold"
                  >
                    {copied === block.key ? (
                      <Check className="w-3.5 h-3.5" />
                    ) : (
                      <Copy className="w-3.5 h-3.5" />
                    )}
                    {copied === block.key ? t('copied') : t('copy')}
                  </button>
                </div>
                <pre className="cs-tonal p-3 text-[11px] font-mono overflow-x-auto">
                  {block.lines.length > 0 ? block.lines.join('\n') : '# No public ports'}
                </pre>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
