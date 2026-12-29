import { useEffect, useState } from 'react';
import {
  ArrowUpCircle,
  Check,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  KeyRound,
  Lock,
  RefreshCw,
  RotateCcw,
  Save,
  Upload,
} from 'lucide-react';
import { api, buildPanelUrl, formatBytes } from '../api';
import { useI18n } from '../i18n';
import type { CoreUpdateInfo, PanelUpdateInfo, ServerSettings } from '../types';

export function SettingsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [settings, setSettings] = useState<ServerSettings | null>(null);
  const [fromEnv, setFromEnv] = useState(false);
  const [currentSecret, setCurrentSecret] = useState('');
  const [newSecret, setNewSecret] = useState('');
  const [saving, setSaving] = useState(false);
  const [panelTls, setPanelTls] = useState<Awaited<ReturnType<typeof api.panelTls>> | null>(null);
  const [tlsBusy, setTlsBusy] = useState(false);
  const [tlsSwitched, setTlsSwitched] = useState(false);
  const [copiedPanelUrl, setCopiedPanelUrl] = useState(false);

  const [coreUpdate, setCoreUpdate] = useState<CoreUpdateInfo | null>(null);
  const [panelUpdate, setPanelUpdate] = useState<PanelUpdateInfo | null>(null);
  const [checkingCore, setCheckingCore] = useState(false);
  const [upgradingCore, setUpgradingCore] = useState(false);
  const [checkingPanel, setCheckingPanel] = useState(false);
  const [upgradingPanel, setUpgradingPanel] = useState(false);

  const load = async () => {
    try {
      const res = await api.getSettings();
      setSettings(res.settings);
      setFromEnv(res.fromEnv);
      try { setPanelTls(await api.panelTls()); } catch { /* older backend */ }
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Load failed', true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  if (!settings) return null;

  const saveGeneral = async () => {
    setSaving(true);
    try {
      const res = await api.updateSettings(settings);
      setSettings(res.settings);
      notify(lang === 'zh' ? '设置已保存并生效' : 'Settings saved');
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Save failed', true);
    } finally {
      setSaving(false);
    }
  };

  const changeSecret = async () => {
    try {
      await api.updateSecret(currentSecret, newSecret);
      setCurrentSecret('');
      setNewSecret('');
      notify(lang === 'zh' ? '面板密码已更新' : 'Panel secret updated');
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Failed', true);
    }
  };

  const handleRestore = async (file: File) => {
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      await api.restoreBackup(parsed);
      notify(lang === 'zh' ? '备份已恢复并热重载' : 'Backup restored & reloaded');
      load();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Restore failed', true);
    }
  };

  const handleCheckCore = async () => {
    setCheckingCore(true);
    try {
      const info = await api.checkCoreUpdate(settings.updateProxy, settings.updateMirror);
      setCoreUpdate(info);
      notify(
        info.updateAvailable
          ? lang === 'zh'
            ? `发现新版本核心 ${info.latestVersion}`
            : `New core ${info.latestVersion} available`
          : lang === 'zh'
          ? `当前核心已是最新版 (${info.currentVersion})`
          : `Core is up to date (${info.currentVersion})`
      );
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Check failed', true);
    } finally {
      setCheckingCore(false);
    }
  };

  const handleUpgradeCore = async () => {
    setUpgradingCore(true);
    try {
      const res = await api.upgradeCore({
        version: coreUpdate?.latestVersion || 'latest',
        proxy: settings.updateProxy,
        mirror: settings.updateMirror,
      });
      notify(
        lang === 'zh'
          ? `核心已升级至 ${res.newVersion}（SHA256 校验通过）`
          : `Upgraded core to ${res.newVersion}`
      );
      await handleCheckCore();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Core upgrade failed', true);
    } finally {
      setUpgradingCore(false);
    }
  };

  const handleCheckPanel = async () => {
    setCheckingPanel(true);
    try {
      const info = await api.checkPanelUpdate(settings.updateProxy, settings.updateMirror);
      setPanelUpdate(info);
      notify(
        info.updateAvailable
          ? lang === 'zh'
            ? `发现新版本面板 ${info.latestVersion}`
            : `New panel ${info.latestVersion} available`
          : lang === 'zh'
          ? `当前面板已是最新版 (${info.currentVersion})`
          : `Panel is up to date (${info.currentVersion})`
      );
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Check failed', true);
    } finally {
      setCheckingPanel(false);
    }
  };

  const handleUpgradePanel = async () => {
    setUpgradingPanel(true);
    try {
      const res = await api.upgradePanel({
        version: panelUpdate?.latestVersion || 'latest',
        proxy: settings.updateProxy,
        mirror: settings.updateMirror,
      });
      notify(
        lang === 'zh'
          ? `面板已升级至 ${res.newVersion}，服务将在 1 秒后自动重启`
          : `Panel upgraded to ${res.newVersion}; restarting service...`
      );
      setTimeout(() => window.location.reload(), 3000);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Panel upgrade failed', true);
    } finally {
      setUpgradingPanel(false);
    }
  };

  return (
    <div className="space-y-5">

      {/* Panel HTTPS */}
      <div className="cs-card p-5 space-y-3 text-xs">
        <h2 className="text-sm font-bold">{lang === 'zh' ? '面板 HTTPS' : 'Panel HTTPS'}</h2>
        {panelTls ? (() => {
          const isSelfSignedActive =
            panelTls.effectiveMode === 'self-signed' ||
            Boolean(panelTls.cert?.isSelfSigned);
          const modeLabel =
            panelTls.effectiveMode === 'off'
              ? lang === 'zh' ? '明文 HTTP' : 'Plain HTTP'
              : panelTls.effectiveMode === 'self-signed'
              ? lang === 'zh' ? '自签证书（无域名兜底）' : 'Self-Signed (Fallback)'
              : panelTls.effectiveMode === 'file'
              ? lang === 'zh' ? '自定义证书文件' : 'Custom PEM File'
              : isSelfSignedActive
              ? lang === 'zh' ? '托管自签证书' : 'Managed Self-Signed'
              : lang === 'zh' ? '正式证书' : 'Trusted Certificate';
          const scheme = panelTls.effectiveMode === 'off' ? 'http:' : 'https:';
          const curHost = window.location.hostname.replace(/^\[|\]$/g, '');
          const curIsIp = /^(\d{1,3}\.){3}\d{1,3}$/.test(curHost) || curHost.includes(':');
          const safeApplied =
            panelTls.appliedDomain &&
            !panelTls.appliedDomain.endsWith('.local') &&
            !panelTls.appliedDomain.startsWith('*.')
              ? panelTls.appliedDomain
              : '';
          const preferredHost =
            panelTls.effectiveMode === 'self-signed'
              ? curIsIp
                ? curHost
                : panelTls.detectedIpv4 || curHost
              : safeApplied || curHost;
          const panelUrl = buildPanelUrl(preferredHost, scheme);
          const activeSetting =
            panelTls.settingMode || (panelTls.effectiveMode === 'off' ? 'off' : '');

          return (
            <>
              <div className="flex flex-wrap items-center gap-2 text-[var(--text-secondary)]">
                <span>{lang === 'zh' ? '当前状态' : 'Current'}:</span>
                <span
                  className={`px-2 py-0.5 rounded-full font-semibold ${
                    panelTls.effectiveMode === 'off'
                      ? 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
                      : isSelfSignedActive
                      ? 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
                      : 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                  }`}
                >
                  {modeLabel}
                </span>
                {panelTls.cert && (
                  <span className="font-mono">
                    {panelTls.cert.subject} · {panelTls.cert.issuer}
                    {typeof panelTls.cert.daysRemaining === 'number' &&
                      ` · ${panelTls.cert.daysRemaining}${lang === 'zh' ? ' 天后到期' : 'd left'}`}
                  </span>
                )}
                {panelTls.envExplicit && (
                  <span className="text-amber-600 dark:text-amber-400">
                    {lang === 'zh' ? '（由环境变量锁定，重启后将被覆盖）' : '(locked by env on restart)'}
                  </span>
                )}
              </div>

              <div className={`cs-tonal px-3 py-2.5 flex flex-wrap items-center justify-between gap-2 ${tlsSwitched ? 'ring-2 ring-emerald-500/35' : ''}`}>
                <div className="flex items-center gap-2 min-w-0">
                  <span className="text-[var(--text-muted)] shrink-0 font-medium">
                    {lang === 'zh' ? '面板地址' : 'Panel URL'}:
                  </span>
                  <a
                    href={panelUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="font-mono font-semibold text-[var(--accent-text)] hover:underline truncate"
                  >
                    {panelUrl}
                  </a>
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    onClick={() => {
                      navigator.clipboard.writeText(panelUrl);
                      setCopiedPanelUrl(true);
                      setTimeout(() => setCopiedPanelUrl(false), 1500);
                    }}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-semibold"
                  >
                    {copiedPanelUrl ? <Check className="w-3 h-3 text-emerald-500" /> : <Copy className="w-3 h-3" />}
                    {copiedPanelUrl ? t('copied') : t('copy')}
                  </button>
                  <a
                    href={panelUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white font-semibold"
                  >
                    <ExternalLink className="w-3 h-3" />
                    {lang === 'zh' ? '打开' : 'Open'}
                  </a>
                </div>
              </div>

              <div className="flex flex-wrap gap-2">
                {(
                  [
                    ['', lang === 'zh' ? '自动（已应用证书/自签）' : 'Auto'],
                    ['self-signed', lang === 'zh' ? '自签（无域名）' : 'Self-signed'],
                    ['off', lang === 'zh' ? '明文 HTTP' : 'Plain HTTP'],
                  ] as const
                ).map(([mode, label]) => {
                  const isActive =
                    (mode === '' && (activeSetting === '' || activeSetting === 'cert')) ||
                    activeSetting === mode;
                  return (
                    <button
                      key={mode}
                      disabled={tlsBusy}
                      className={`px-3 py-1.5 rounded-xl font-semibold transition disabled:opacity-50 ${
                        isActive
                          ? 'bg-[var(--accent)] text-white'
                          : 'bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] text-[var(--text-primary)]'
                      }`}
                      onClick={async () => {
                        setTlsBusy(true);
                        try {
                          const r = await api.setPanelTls(mode);
                          const updated = await api.panelTls();
                          setPanelTls(updated);
                          setTlsSwitched(true);
                          notify(
                            r.needsRestart
                              ? lang === 'zh'
                                ? '已保存，重启面板后生效'
                                : 'Saved; restart panel to apply'
                              : lang === 'zh'
                              ? '已热切换生效，请使用上方最新面板地址访问'
                              : 'Switched live; use the Panel URL shown above'
                          );
                        } catch (e) {
                          notify(e instanceof Error ? e.message : 'Failed', true);
                        } finally {
                          setTlsBusy(false);
                        }
                      }}
                    >
                      {label}
                    </button>
                  );
                })}
              </div>

              <p className="text-[var(--text-muted)]">
                {panelTls.effectiveMode === 'off'
                  ? lang === 'zh'
                    ? '当前面板使用明文 HTTP 监听。如需启用原生 HTTPS，请切换到「自动」或「自签」并重启面板。'
                    : 'Panel is serving plain HTTP. Switch to Auto or Self-signed and restart to enable native HTTPS.'
                  : isSelfSignedActive
                  ? lang === 'zh'
                    ? '当前为自签证书，请用上方纯 IP 地址访问（不要用开了 HSTS 的域名，否则浏览器会拦截）。如需正式绿锁证书，到「证书与续期」页点击卡片上的「应用证书」即可热切换。'
                    : 'Currently self-signed—open via pure IP (HSTS domains will be blocked). Apply a trusted cert on the Certificates page to hot-switch.'
                  : lang === 'zh'
                  ? '当前已启用正式证书，证书续期或同步后 60 秒内自动热重载，无需重启面板。'
                  : 'Trusted certificate is active and hot-reloads within 60 seconds after renewal or sync.'}
              </p>
            </>
          );
        })() : (
          <p className="text-[var(--text-muted)]">…</p>
        )}
      </div>
      {/* General Settings */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <h2 className="text-sm font-bold">
          {lang === 'zh' ? '基础配置' : 'General Settings'}
        </h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <label className="space-y-1">
            <span>{lang === 'zh' ? '服务器名称' : 'Server Name'}</span>
            <input
              className="cs-input"
              value={settings.serverName}
              onChange={(e) => setSettings({ ...settings, serverName: e.target.value })}
            />
          </label>
          <label className="space-y-1">
            <span className="flex items-center gap-1.5">
              {lang === 'zh'
                ? '默认公网域名或 IP（用于分享链接与订阅）'
                : 'Default Public Domain or IP'}
              {settings.appliedDomain && (
                <span className="inline-flex items-center gap-1 text-[10px] font-semibold px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400">
                  <Lock className="w-3 h-3" />
                  {lang === 'zh' ? '已由证书锁定' : 'Locked by Cert'}
                </span>
              )}
            </span>
            <input
              className="cs-input font-mono disabled:opacity-70 disabled:cursor-not-allowed"
              placeholder="node.example.com"
              disabled={Boolean(settings.appliedDomain)}
              value={settings.appliedDomain || settings.publicHost}
              onChange={(e) => setSettings({ ...settings, publicHost: e.target.value })}
            />
            {settings.appliedDomain && (
              <span className="text-[11px] text-[var(--text-muted)] block">
                {lang === 'zh'
                  ? '域名已由证书一键应用锁定，如需修改请前往「TLS 证书」页面重新应用或解除应用。'
                  : 'Locked by certificate apply. Change or unapply on the TLS Certificates page.'}
              </span>
            )}
          </label>
          <label className="space-y-1">
            <span>{lang === 'zh' ? 'Concord 日志级别' : 'Concord Log Level'}</span>
            <select
              className="cs-input font-mono"
              value={settings.logLevel}
              onChange={(e) => setSettings({ ...settings, logLevel: e.target.value })}
            >
              <option value="error">error</option>
              <option value="warning">warning</option>
              <option value="info">info</option>
              <option value="debug">debug</option>
            </select>
          </label>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 self-end">
            <label className="cs-tonal p-3 flex items-start gap-2 cursor-pointer">
              <input
                type="checkbox"
                className="mt-0.5"
                checked={settings.ipv6}
                onChange={(e) => setSettings({ ...settings, ipv6: e.target.checked })}
              />
              <div>
                <div>{lang === 'zh' ? '启用 IPv6' : 'Enable IPv6'}</div>
                <div className="text-[11px] text-[var(--text-muted)] mt-0.5">
                  {lang === 'zh'
                    ? '控制核心出站与订阅配置是否启用 IPv6（不会改动已有节点的监听地址）'
                    : 'Toggles IPv6 for core outbound & client subscription YAML (does not alter existing inbounds)'}
                </div>
              </div>
            </label>
            <label className="cs-tonal p-3 flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={settings.autoManageFirewall}
                onChange={(e) =>
                  setSettings({ ...settings, autoManageFirewall: e.target.checked })
                }
              />
              <span>{lang === 'zh' ? '自动开关本机防火墙' : 'Auto Host Firewall'}</span>
            </label>
          </div>
        </div>
        <div className="flex justify-end">
          <button
            disabled={saving}
            onClick={saveGeneral}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
          >
            <Save className="w-3.5 h-3.5" />
            {t('save')}
          </button>
        </div>
      </div>

      {/* Auto-Upgrade & Version Management */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <div>
            <h3 className="text-sm font-bold flex items-center gap-2">
              <ArrowUpCircle className="w-4 h-4 text-emerald-500" />
              {lang === 'zh' ? '自动更新与版本管理' : 'Updates & Auto-Upgrade'}
            </h3>
            <p className="text-[var(--text-muted)] mt-1">
              {lang === 'zh'
                ? 'Concord 核心独立存放在数据目录 bin/ 中，支持定时自动更新与手动一键更新（SHA256 校验 + 预检失败自动回滚）。'
                : 'Concord core lives in <data_dir>/bin and supports scheduled auto-updates or one-click upgrades with SHA256 verification and automatic rollback.'}
            </p>
          </div>
        </div>

        {/* Auto-update schedule controls */}
        <div className="cs-tonal p-4 space-y-3">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <label className="p-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-start gap-2.5 cursor-pointer">
              <input
                type="checkbox"
                className="mt-0.5"
                checked={settings.autoUpdatePanel}
                onChange={(e) => setSettings({ ...settings, autoUpdatePanel: e.target.checked })}
              />
              <div>
                <div className="font-semibold">
                  {lang === 'zh' ? '开启面板自动更新（默认开启）' : 'Auto-Update Panel (Default On)'}
                </div>
                <div className="text-[11px] text-[var(--text-muted)] mt-0.5">
                  {lang === 'zh'
                    ? '检测到新版本后自动校验 SHA256 并热替换重启（原生 systemd 部署生效）'
                    : 'Automatically verifies SHA256 and restarts systemd service on new releases'}
                </div>
              </div>
            </label>

            <label className="p-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-start gap-2.5 cursor-pointer">
              <input
                type="checkbox"
                className="mt-0.5"
                checked={settings.autoUpdateCore}
                onChange={(e) => setSettings({ ...settings, autoUpdateCore: e.target.checked })}
              />
              <div>
                <div className="font-semibold">
                  {lang === 'zh'
                    ? '开启 Concord 核心后台自动更新'
                    : 'Auto-Update Concord Core'}
                </div>
                <div className="text-[11px] text-[var(--text-muted)] mt-0.5">
                  {lang === 'zh'
                    ? '自动拉取上游新核心，执行 concord -t 预检并在失败时自动回滚'
                    : 'Pulls upstream Concord core with preflight validation and rollback'}
                </div>
              </div>
            </label>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
            <div className="flex items-center gap-2">
              <span className="text-[var(--text-muted)]">
                {lang === 'zh' ? '自动检查周期（小时）' : 'Check Interval (hours)'}
              </span>
              <input
                type="number"
                min={1}
                max={720}
                className="cs-input !w-20 font-mono"
                value={settings.autoUpdateIntervalHours}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    autoUpdateIntervalHours: Math.max(1, Number(e.target.value) || 24),
                  })
                }
              />
            </div>
            <button
              disabled={saving}
              onClick={saveGeneral}
              className="px-3.5 py-1.5 rounded-lg font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white"
            >
              {lang === 'zh' ? '保存更新策略' : 'Save Policy'}
            </button>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <label className="space-y-1">
              <span>{lang === 'zh' ? 'GitHub 下载镜像前缀（可选）' : 'GitHub Mirror Prefix (optional)'}</span>
              <input
                className="cs-input font-mono"
                placeholder="https://ghfast.top"
                value={settings.updateMirror}
                onChange={(e) => setSettings({ ...settings, updateMirror: e.target.value })}
              />
            </label>
            <label className="space-y-1">
              <span>{lang === 'zh' ? '更新下载代理（可选）' : 'Download Proxy URL (optional)'}</span>
              <input
                className="cs-input font-mono"
                placeholder="http://127.0.0.1:7890"
                value={settings.updateProxy}
                onChange={(e) => setSettings({ ...settings, updateProxy: e.target.value })}
              />
            </label>
          </div>
        </div>

        {/* Manual Actions: Core + Panel */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          <div className="cs-tonal p-4 space-y-3">
            <div className="flex items-center justify-between gap-2">
              <span className="font-bold">Concord Core</span>
              <div className="flex gap-1.5">
                <button
                  disabled={checkingCore || upgradingCore}
                  onClick={handleCheckCore}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg font-semibold bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
                >
                  <RefreshCw className={`w-3 h-3 ${checkingCore ? 'animate-spin' : ''}`} />
                  {lang === 'zh' ? '检查' : 'Check'}
                </button>
                <button
                  disabled={upgradingCore || checkingCore || !coreUpdate?.updateAvailable}
                  title={
                    !coreUpdate
                      ? lang === 'zh'
                        ? '请先点击「检查」查看是否有新版本'
                        : 'Click Check first'
                      : !coreUpdate.updateAvailable
                      ? lang === 'zh'
                        ? '当前已是最新版本'
                        : 'Already up to date'
                      : undefined
                  }
                  onClick={handleUpgradeCore}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg font-semibold bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 disabled:cursor-not-allowed text-white"
                >
                  <ArrowUpCircle className="w-3 h-3" />
                  {upgradingCore
                    ? '...'
                    : coreUpdate?.updateAvailable
                    ? `${lang === 'zh' ? '升级' : 'Upgrade'} ${coreUpdate.latestVersion}`
                    : coreUpdate
                    ? lang === 'zh'
                      ? '已是最新'
                      : 'Up to Date'
                    : lang === 'zh'
                    ? '更新核心'
                    : 'Update Core'}
                </button>
              </div>
            </div>
            {coreUpdate && (
              <div className="space-y-1 text-[11px] font-mono text-[var(--text-secondary)]">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1.5">
                    <CheckCircle2
                      className={`w-3.5 h-3.5 ${
                        coreUpdate.updateAvailable ? 'text-amber-500' : 'text-emerald-500'
                      }`}
                    />
                    {coreUpdate.currentVersion} → <strong>{coreUpdate.latestVersion}</strong> (
                    {formatBytes(coreUpdate.assetSize)})
                  </span>
                  {coreUpdate.releaseUrl && (
                    <a
                      href={coreUpdate.releaseUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="text-[var(--accent-text)] inline-flex items-center gap-0.5 hover:underline"
                    >
                      Notes <ExternalLink className="w-3 h-3" />
                    </a>
                  )}
                </div>
                <div className="text-[var(--text-muted)] truncate">{coreUpdate.corePath}</div>
              </div>
            )}
          </div>

          <div className="cs-tonal p-4 space-y-3">
            <div className="flex items-center justify-between gap-2">
              <span className="font-bold">Concord Server Panel</span>
              <div className="flex gap-1.5">
                <button
                  disabled={checkingPanel || upgradingPanel}
                  onClick={handleCheckPanel}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg font-semibold bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
                >
                  <RefreshCw className={`w-3 h-3 ${checkingPanel ? 'animate-spin' : ''}`} />
                  {lang === 'zh' ? '检查' : 'Check'}
                </button>
                <button
                  disabled={
                    upgradingPanel ||
                    checkingPanel ||
                    !panelUpdate?.updateAvailable ||
                    !panelUpdate.canSelfUpgrade
                  }
                  title={
                    !panelUpdate
                      ? lang === 'zh'
                        ? '请先点击「检查」查看是否有新版本'
                        : 'Click Check first'
                      : !panelUpdate.updateAvailable
                      ? lang === 'zh'
                        ? '当前已是最新版本'
                        : 'Already up to date'
                      : !panelUpdate.canSelfUpgrade
                      ? lang === 'zh'
                        ? 'Docker 环境请拉取新镜像更新'
                        : 'Pull latest Docker image to upgrade'
                      : undefined
                  }
                  onClick={handleUpgradePanel}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-50 disabled:cursor-not-allowed text-white"
                >
                  <ArrowUpCircle className="w-3 h-3" />
                  {upgradingPanel
                    ? '...'
                    : panelUpdate?.updateAvailable
                    ? `${lang === 'zh' ? '升级' : 'Upgrade'} ${panelUpdate.latestVersion}`
                    : panelUpdate
                    ? lang === 'zh'
                      ? '已是最新'
                      : 'Up to Date'
                    : lang === 'zh'
                    ? '更新面板'
                    : 'Update Panel'}
                </button>
              </div>
            </div>
            {panelUpdate && (
              <div className="space-y-1 text-[11px] font-mono text-[var(--text-secondary)]">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1.5">
                    <CheckCircle2
                      className={`w-3.5 h-3.5 ${
                        panelUpdate.updateAvailable ? 'text-amber-500' : 'text-emerald-500'
                      }`}
                    />
                    {panelUpdate.currentVersion} → <strong>{panelUpdate.latestVersion}</strong> (
                    {formatBytes(panelUpdate.assetSize)})
                  </span>
                  {panelUpdate.releaseUrl && (
                    <a
                      href={panelUpdate.releaseUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="text-[var(--accent-text)] inline-flex items-center gap-0.5 hover:underline"
                    >
                      Notes <ExternalLink className="w-3 h-3" />
                    </a>
                  )}
                </div>
                {!panelUpdate.canSelfUpgrade && (
                  <div className="text-amber-600 dark:text-amber-400 font-sans">
                    {lang === 'zh'
                      ? 'Docker 环境请拉取新镜像更新面板'
                      : 'In Docker, pull the latest image to update the panel'}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Security & Secret Rotation */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <h3 className="text-sm font-bold flex items-center gap-2">
          <KeyRound className="w-4 h-4 text-[var(--accent)]" />
          {lang === 'zh' ? '面板密码' : 'Panel Secret'}
        </h3>
        {fromEnv ? (
          <p className="text-[var(--text-muted)]">
            {lang === 'zh'
              ? '当前密码由环境变量 CONCORD_WEB_SECRET 控制。如需修改请编辑 /etc/concord-server/env 或运行 concord-server reset-secret。'
              : 'Managed via CONCORD_WEB_SECRET. Edit /etc/concord-server/env or run concord-server reset-secret.'}
          </p>
        ) : (
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
            <label className="space-y-1">
              <span>{lang === 'zh' ? '当前密码' : 'Current Secret'}</span>
              <input
                type="password"
                className="cs-input"
                value={currentSecret}
                onChange={(e) => setCurrentSecret(e.target.value)}
              />
            </label>
            <label className="space-y-1">
              <span>{lang === 'zh' ? '新密码（至少 8 位）' : 'New Secret (min 8 chars)'}</span>
              <input
                type="password"
                className="cs-input"
                value={newSecret}
                onChange={(e) => setNewSecret(e.target.value)}
              />
            </label>
            <button
              onClick={changeSecret}
              className="px-4 py-2 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
            >
              {lang === 'zh' ? '更新密码' : 'Update Secret'}
            </button>
          </div>
        )}
      </div>

      {/* Backup, Restore & Traffic Reset */}
      <div className="cs-card p-5 space-y-3 text-xs">
        <h3 className="text-sm font-bold">
          {lang === 'zh' ? '备份与维护' : 'Backup & Maintenance'}
        </h3>
        <div className="flex flex-wrap gap-2.5">
          <a
            href={api.backupUrl()}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
          >
            <Download className="w-3.5 h-3.5" />
            {lang === 'zh' ? '导出配置备份 (JSON)' : 'Download Backup (JSON)'}
          </a>
          <label className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)] cursor-pointer">
            <Upload className="w-3.5 h-3.5" />
            {lang === 'zh' ? '恢复备份' : 'Restore Backup'}
            <input
              type="file"
              accept="application/json"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) handleRestore(f);
              }}
            />
          </label>
          <button
            onClick={async () => {
              if (!window.confirm(lang === 'zh' ? '确认清零累计流量统计？' : 'Reset traffic?')) {
                return;
              }
              await api.resetTraffic();
              notify(lang === 'zh' ? '流量统计已清零' : 'Traffic counters reset');
            }}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl font-semibold bg-rose-500/10 text-rose-500 hover:bg-rose-500/20"
          >
            <RotateCcw className="w-3.5 h-3.5" />
            {lang === 'zh' ? '清零流量统计' : 'Reset Traffic Counters'}
          </button>
        </div>
      </div>
    </div>
  );
}
