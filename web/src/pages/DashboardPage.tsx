import { useEffect, useState } from 'react';
import {
  Activity,
  ArrowDownUp,
  Cpu,
  Gauge,
  HardDrive,
  RefreshCw,
  RotateCcw,
  Server,
  ShieldCheck,
  Zap,
} from 'lucide-react';
import { api, formatBytes, formatUptime, getBasePath } from '../api';
import { useI18n } from '../i18n';
import type { OverviewResponse } from '../types';

export function DashboardPage({
  onNavigate,
  notify,
}: {
  onNavigate: (tab: string) => void;
  notify: (msg: string, err?: boolean) => void;
}) {
  const { t, lang } = useI18n();
  const [data, setData] = useState<OverviewResponse | null>(null);
  const [speed, setSpeed] = useState<{ up: number; down: number }>({ up: 0, down: 0 });
  const [busy, setBusy] = useState(false);

  const load = async () => {
    try {
      const ov = await api.overview();
      setData(ov);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed to load overview', true);
    }
  };

  useEffect(() => {
    load();
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  }, []);

  // Live speed WebSocket from Concord core
  useEffect(() => {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const wsUrl = `${proto}//${window.location.host}${getBasePath()}/api/core/ws/traffic`;
    let ws: WebSocket | null = null;
    try {
      ws = new WebSocket(wsUrl);
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data) as { up?: number; down?: number };
          setSpeed({ up: msg.up ?? 0, down: msg.down ?? 0 });
        } catch {
          // ignore
        }
      };
    } catch {
      // ignore
    }
    return () => {
      ws?.close();
    };
  }, []);

  const handleAction = async (kind: 'reload' | 'restart' | 'bbr') => {
    setBusy(true);
    try {
      if (kind === 'reload') {
        const res = await api.reloadCore();
        if (!res.ok) throw new Error(res.error);
        notify(lang === 'zh' ? '核心配置已热重载' : 'Core hot-reloaded');
      } else if (kind === 'restart') {
        const res = await api.restartCore();
        if (!res.ok) throw new Error(res.error);
        notify(lang === 'zh' ? '核心已重启' : 'Core restarted');
      } else {
        await api.applyBbr();
        notify(lang === 'zh' ? '已应用 BBR + QUIC 内核优化' : 'Applied BBR + QUIC kernel tuning');
      }
      await load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Operation failed', true);
    } finally {
      setBusy(false);
    }
  };

  if (!data) {
    return (
      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4 animate-pulse">
        {[1, 2, 3, 4].map((n) => (
          <div key={n} className="cs-card h-32 p-5" />
        ))}
      </div>
    );
  }

  const { core, system, traffic } = data;
  const totalRustRss = core.memoryRssBytes + core.controlRssBytes;
  const memPct =
    system.memTotalBytes > 0
      ? Math.min(100, Math.round((system.memUsedBytes / system.memTotalBytes) * 100))
      : 0;
  const swapPct =
    system.swapTotalBytes > 0
      ? Math.min(100, Math.round((system.swapUsedBytes / system.swapTotalBytes) * 100))
      : 0;

  return (
    <div className="space-y-5">
      {/* Hero Core Status Banner */}
      <div className="cs-card p-5 flex flex-col md:flex-row md:items-center md:justify-between gap-4">
        <div className="flex items-start gap-4">
          <div
            className={`w-12 h-12 rounded-2xl flex items-center justify-center shrink-0 ${
              core.running
                ? 'bg-emerald-500/15 text-emerald-500'
                : 'bg-rose-500/15 text-rose-500'
            }`}
          >
            <Server className="w-6 h-6" />
          </div>
          <div>
            <div className="flex items-center gap-2.5 flex-wrap">
              <h2 className="text-lg font-bold tracking-tight">{data.serverName}</h2>
              <span
                className={`inline-flex items-center gap-1.5 text-xs font-semibold px-2.5 py-0.5 rounded-full ${
                  core.running
                    ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                    : 'bg-rose-500/15 text-rose-600 dark:text-rose-400'
                }`}
              >
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    core.running ? 'bg-emerald-500 animate-pulse' : 'bg-rose-500'
                  }`}
                />
                {core.running ? t('coreRunning') : t('coreStopped')}
              </span>
              <span className="text-xs font-mono px-2 py-0.5 rounded-full bg-[var(--bg-tonal)] text-[var(--text-secondary)]">
                {core.concordVersion}
              </span>
            </div>
            <p className="text-xs text-[var(--text-muted)] mt-1 font-mono">
              {system.hostname} · {system.os}/{system.arch} · Kernel {system.kernel} · Uptime{' '}
              {formatUptime(core.uptimeSeconds || system.uptimeSeconds)}
            </p>
            {core.lastError && (
              <p className="text-xs text-rose-500 mt-1.5 font-mono">{core.lastError}</p>
            )}
            {core.lastCheck?.warnings && core.lastCheck.warnings.length > 0 && (
              <div className="mt-1.5 space-y-0.5">
                {core.lastCheck.warnings.map((w, idx) => (
                  <p key={idx} className="text-xs text-amber-600 dark:text-amber-400 font-mono">
                    {w.message}
                  </p>
                ))}
              </div>
            )}
          </div>
        </div>

        <div className="flex items-center gap-2 flex-wrap">
          <button
            disabled={busy}
            onClick={() => handleAction('reload')}
            className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] text-[var(--text-primary)] transition"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${busy ? 'animate-spin' : ''}`} />
            {t('reload')}
          </button>
          <button
            disabled={busy}
            onClick={() => handleAction('restart')}
            className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white transition"
          >
            <RotateCcw className="w-3.5 h-3.5" />
            {t('restart')}
          </button>
        </div>
      </div>

      {/* 4 Primary KPI Cards */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
        <div className="cs-card p-5">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>{t('memoryFootprint')}</span>
            <Zap className="w-4 h-4 text-emerald-500" />
          </div>
          <div className="text-2xl font-bold tabular-nums mt-2">
            {totalRustRss > 0 ? formatBytes(totalRustRss) : '—'}
          </div>
          <div className="text-xs text-[var(--text-muted)] mt-1.5 font-mono tabular-nums">
            Core {formatBytes(core.memoryRssBytes)} · Panel {formatBytes(core.controlRssBytes)}
          </div>
        </div>

        <div className="cs-card p-5">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>{t('systemMemory')}</span>
            <HardDrive className="w-4 h-4 text-[var(--accent)]" />
          </div>
          <div className="text-2xl font-bold tabular-nums mt-2">
            {system.memTotalBytes > 0 ? `${memPct}%` : '—'}
          </div>
          <div className="w-full h-1.5 rounded-full bg-[var(--bg-tonal)] overflow-hidden mt-2">
            <div
              className={`h-full rounded-full transition-all ${
                memPct > 85 ? 'bg-rose-500' : memPct > 65 ? 'bg-amber-500' : 'bg-[var(--accent)]'
              }`}
              style={{ width: `${memPct}%` }}
            />
          </div>
          <div className="text-xs text-[var(--text-muted)] mt-1.5 font-mono tabular-nums">
            {formatBytes(system.memUsedBytes)} / {formatBytes(system.memTotalBytes)}
            {system.swapTotalBytes > 0 ? ` · Swap ${swapPct}%` : ''}
          </div>
        </div>

        <div className="cs-card p-5">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>{t('totalTraffic')}</span>
            <ArrowDownUp className="w-4 h-4 text-sky-500" />
          </div>
          <div className="text-2xl font-bold tabular-nums mt-2">
            {formatBytes(traffic.uploadBytes + traffic.downloadBytes)}
          </div>
          <div className="text-xs text-[var(--text-muted)] mt-1.5 font-mono tabular-nums">
            ↑ {formatBytes(speed.up)}/s · ↓ {formatBytes(speed.down)}/s
          </div>
        </div>

        <div className="cs-card p-5">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>{t('bbrStatus')}</span>
            <Gauge className="w-4 h-4 text-violet-500" />
          </div>
          <div className="flex items-center gap-2 mt-2">
            <span className="text-2xl font-bold uppercase font-mono">
              {system.tuning.congestionControl}
            </span>
            <span
              className={`text-[11px] font-semibold px-2 py-0.5 rounded-full ${
                system.tuning.bbrEnabled
                  ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                  : 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
              }`}
            >
              {system.tuning.bbrEnabled ? t('bbrOptimal') : t('bbrNotEnabled')}
            </span>
          </div>
          <div className="text-xs text-[var(--text-muted)] mt-1.5 font-mono">
            qdisc: {system.tuning.defaultQdisc} · QUIC{' '}
            {system.tuning.quicBuffersOptimal ? 'OK' : 'Default'}
          </div>
        </div>
      </div>

      {/* Quick Action & Health Row */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="cs-card p-5 lg:col-span-2 space-y-3">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-bold flex items-center gap-2">
              <Activity className="w-4 h-4 text-[var(--accent)]" />
              {lang === 'zh' ? '节点与资源概览' : 'Node & Resource Overview'}
            </h3>
            <button
              onClick={() => onNavigate('inbounds')}
              className="text-xs font-semibold text-[var(--accent-text)] hover:underline"
            >
              {lang === 'zh' ? '管理入站 →' : 'Manage Inbounds →'}
            </button>
          </div>
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
            <div className="cs-tonal p-3.5">
              <div className="text-[11px] text-[var(--text-muted)]">{t('activeInbounds')}</div>
              <div className="text-lg font-bold tabular-nums mt-1">
                {data.inboundsEnabled} / {data.inboundsTotal}
              </div>
            </div>
            <div className="cs-tonal p-3.5">
              <div className="text-[11px] text-[var(--text-muted)]">
                {lang === 'zh' ? '托管证书' : 'Managed Certs'}
              </div>
              <div className="text-lg font-bold tabular-nums mt-1">{data.certsTotal}</div>
            </div>
            <div className="cs-tonal p-3.5">
              <div className="text-[11px] text-[var(--text-muted)]">
                {lang === 'zh' ? 'CPU 核心 / 负载' : 'CPU / Load'}
              </div>
              <div className="text-lg font-bold tabular-nums mt-1 font-mono">
                {system.cpuCores}c · {system.loadAvg[0].toFixed(2)}
              </div>
            </div>
            <div className="cs-tonal p-3.5">
              <div className="text-[11px] text-[var(--text-muted)]">
                {lang === 'zh' ? '面板监听' : 'Panel Bind'}
              </div>
              <div className="text-sm font-bold mt-1.5 font-mono truncate">
                {data.bindHost}:{data.webPort}
              </div>
            </div>
          </div>
          <div className="flex flex-wrap gap-2 pt-1 text-xs">
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[var(--bg-tonal)] text-[var(--text-secondary)]">
              <Cpu className="w-3.5 h-3.5" />
              ↑ {formatBytes(traffic.uploadBytes)} / ↓ {formatBytes(traffic.downloadBytes)}
            </span>
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[var(--bg-tonal)] text-[var(--text-secondary)]">
              <ShieldCheck className="w-3.5 h-3.5 text-emerald-500" />
              {data.basePath
                ? `Secret Path: ${data.basePath}`
                : lang === 'zh'
                ? '安全路径：默认根路径（建议配置自定义路径或绑定 127.0.0.1）'
                : 'Path: / (tip: use secret path or 127.0.0.1 bind)'}
            </span>
            {data.appliedDomain && (
              <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 font-mono">
                Domain: {data.appliedDomain}
              </span>
            )}
          </div>
        </div>

        <div className="cs-card p-5 flex flex-col justify-between gap-3">
          <div>
            <h3 className="text-sm font-bold">
              {lang === 'zh' ? '网络与证书维护' : 'Network & Certificates'}
            </h3>
            <p className="text-xs text-[var(--text-muted)] mt-1.5 leading-relaxed">
              {lang === 'zh'
                ? '可在此快速启用内核 BBR 与 QUIC 缓冲区参数，或管理 TLS 证书（支持 ACME 自动续期与同步本机 1Panel / Nginx 已有证书目录）。'
                : 'Enable kernel BBR and QUIC buffer tuning, or manage TLS certificates via ACME auto-renewal or local host directory sync.'}
            </p>
          </div>
          <div className="flex flex-col gap-2">
            {!system.tuning.bbrEnabled && system.tuning.canModifySysctl && (
              <button
                disabled={busy}
                onClick={() => handleAction('bbr')}
                className="w-full py-2 rounded-xl text-xs font-semibold bg-emerald-600 hover:bg-emerald-500 text-white transition"
              >
                {t('applyBbr')}
              </button>
            )}
            <button
              onClick={() => onNavigate('certs')}
              className="w-full py-2 rounded-xl text-xs font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] transition"
            >
              {lang === 'zh' ? '管理 TLS 证书' : 'Manage TLS Certificates'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
