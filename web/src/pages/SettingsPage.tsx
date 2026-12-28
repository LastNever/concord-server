import { useEffect, useState } from 'react';
import {
  ArrowUpCircle,
  CheckCircle2,
  Download,
  ExternalLink,
  KeyRound,
  RefreshCw,
  RotateCcw,
  Save,
  Upload,
} from 'lucide-react';
import { api, formatBytes } from '../api';
import { useI18n } from '../i18n';
import type { CoreUpdateInfo, ServerSettings } from '../types';

export function SettingsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { t, lang } = useI18n();
  const [settings, setSettings] = useState<ServerSettings | null>(null);
  const [fromEnv, setFromEnv] = useState(false);
  const [currentSecret, setCurrentSecret] = useState('');
  const [newSecret, setNewSecret] = useState('');
  const [saving, setSaving] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<CoreUpdateInfo | null>(null);
  const [checkingCore, setCheckingCore] = useState(false);
  const [upgradingCore, setUpgradingCore] = useState(false);
  const [dlMirror, setDlMirror] = useState('');
  const [dlProxy, setDlProxy] = useState('');

  const load = async () => {
    try {
      const res = await api.getSettings();
      setSettings(res.settings);
      setFromEnv(res.fromEnv);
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
      notify(lang === 'zh' ? '服务器设置已保存并生效' : 'Settings saved');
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
      const info = await api.checkCoreUpdate(dlProxy, dlMirror);
      setUpdateInfo(info);
      notify(
        info.updateAvailable
          ? lang === 'zh'
            ? `发现新版本 Concord 核心 ${info.latestVersion}`
            : `New Concord core ${info.latestVersion} available`
          : lang === 'zh'
          ? `当前核心已是最新版 (${info.currentVersion})`
          : `Core is up to date (${info.currentVersion})`
      );
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Update check failed', true);
    } finally {
      setCheckingCore(false);
    }
  };

  const handleUpgradeCore = async () => {
    setUpgradingCore(true);
    try {
      const res = await api.upgradeCore({
        version: updateInfo?.latestVersion || 'latest',
        proxy: dlProxy,
        mirror: dlMirror,
      });
      notify(
        lang === 'zh'
          ? `核心已升级至 ${res.newVersion}（SHA256 校验通过，已持久化）`
          : `Upgraded core to ${res.newVersion} (SHA256 verified)`
      );
      await handleCheckCore();
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Core upgrade failed', true);
    } finally {
      setUpgradingCore(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* General Server Identity */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <h2 className="text-sm font-bold">
          {lang === 'zh' ? '服务器基础信息' : 'Server Identity & Core Options'}
        </h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <label className="space-y-1">
            <span>{lang === 'zh' ? '节点名称（显示在面板和订阅文件名）' : 'Server Name'}</span>
            <input
              className="cs-input"
              value={settings.serverName}
              onChange={(e) => setSettings({ ...settings, serverName: e.target.value })}
            />
          </label>
          <label className="space-y-1">
            <span>
              {lang === 'zh'
                ? '默认公网域名或 IP（用于生成分享链接与订阅）'
                : 'Default Public Domain or IP'}
            </span>
            <input
              className="cs-input font-mono"
              placeholder="node.example.com"
              value={settings.publicHost}
              onChange={(e) => setSettings({ ...settings, publicHost: e.target.value })}
            />
          </label>
          <label className="space-y-1">
            <span>{lang === 'zh' ? 'Concord 日志级别' : 'Concord Log Level'}</span>
            <select
              className="cs-input font-mono"
              value={settings.logLevel}
              onChange={(e) => setSettings({ ...settings, logLevel: e.target.value })}
            >
              <option value="error">error</option>
              <option value="warning">warning (推荐 · 省 IO)</option>
              <option value="info">info</option>
              <option value="debug">debug</option>
            </select>
          </label>
          <label className="cs-tonal p-3 flex items-center gap-2 self-end cursor-pointer">
            <input
              type="checkbox"
              checked={settings.ipv6}
              onChange={(e) => setSettings({ ...settings, ipv6: e.target.checked })}
            />
            <span>{lang === 'zh' ? '启用 IPv6 监听与出口' : 'Enable IPv6'}</span>
          </label>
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

      {/* Persisted Concord Core Update Card */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <div>
            <h3 className="text-sm font-bold flex items-center gap-2">
              <ArrowUpCircle className="w-4 h-4 text-emerald-500" />
              {lang === 'zh'
                ? 'Concord 核心版本检测与在线升级（独立持久化）'
                : 'Concord Core Version & In-Panel Upgrade'}
            </h3>
            <p className="text-[var(--text-muted)] mt-1">
              {lang === 'zh'
                ? '核心文件独立持久化在数据目录 bin/ 中，无需重拉 Docker 镜像或重装面板即可随时校验 SHA256 并热升级（预检失败自动回滚）。'
                : 'Persisted in <data_dir>/bin so you can upgrade Concord core anytime without rebuilding Docker images (SHA256 verified + automatic rollback).'}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              disabled={checkingCore || upgradingCore}
              onClick={handleCheckCore}
              className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl font-semibold bg-[var(--bg-tonal)] hover:bg-[var(--bg-tonal-hover)]"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${checkingCore ? 'animate-spin' : ''}`} />
              {lang === 'zh' ? '检查更新' : 'Check Updates'}
            </button>
            <button
              disabled={upgradingCore || checkingCore}
              onClick={handleUpgradeCore}
              className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl font-semibold bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white"
            >
              <ArrowUpCircle className="w-3.5 h-3.5" />
              {upgradingCore
                ? lang === 'zh'
                  ? '下载校验升级中...'
                  : 'Upgrading...'
                : updateInfo?.updateAvailable
                ? lang === 'zh'
                  ? `升级到 ${updateInfo.latestVersion}`
                  : `Upgrade to ${updateInfo.latestVersion}`
                : lang === 'zh'
                ? '立即拉取最新核心'
                : 'Install Latest Core'}
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <label className="space-y-1">
            <span>{lang === 'zh' ? '下载镜像前缀（可选）' : 'GitHub Mirror Prefix (optional)'}</span>
            <input
              className="cs-input font-mono"
              placeholder="https://ghfast.top"
              value={dlMirror}
              onChange={(e) => setDlMirror(e.target.value)}
            />
          </label>
          <label className="space-y-1">
            <span>{lang === 'zh' ? 'HTTP/SOCKS5 代理（可选）' : 'Proxy URL (optional)'}</span>
            <input
              className="cs-input font-mono"
              placeholder="http://127.0.0.1:7890"
              value={dlProxy}
              onChange={(e) => setDlProxy(e.target.value)}
            />
          </label>
        </div>

        {updateInfo && (
          <div className="cs-tonal p-4 space-y-2">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <div className="flex items-center gap-2 font-mono">
                <CheckCircle2
                  className={`w-4 h-4 ${
                    updateInfo.updateAvailable ? 'text-amber-500' : 'text-emerald-500'
                  }`}
                />
                <span>Current: {updateInfo.currentVersion}</span>
                <span>→</span>
                <span className="font-bold">Latest: {updateInfo.latestVersion}</span>
                <span className="text-[var(--text-muted)]">
                  ({formatBytes(updateInfo.assetSize)})
                </span>
              </div>
              {updateInfo.releaseUrl && (
                <a
                  href={updateInfo.releaseUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1 text-[var(--accent-text)] font-semibold hover:underline"
                >
                  Release Notes <ExternalLink className="w-3 h-3" />
                </a>
              )}
            </div>
            <div className="text-[11px] font-mono text-[var(--text-muted)]">
              Path: {updateInfo.corePath} · Asset: {updateInfo.assetName}
            </div>
            {updateInfo.releaseNotes && (
              <pre className="mt-2 max-h-40 overflow-auto text-[11px] font-mono whitespace-pre-wrap text-[var(--text-secondary)] border-t border-[var(--border-subtle)] pt-2">
                {updateInfo.releaseNotes}
              </pre>
            )}
          </div>
        )}
      </div>

      {/* Security & Secret Rotation */}
      <div className="cs-card p-5 space-y-4 text-xs">
        <h3 className="text-sm font-bold flex items-center gap-2">
          <KeyRound className="w-4 h-4 text-[var(--accent)]" />
          {lang === 'zh' ? '面板密钥管理' : 'Panel Secret Management'}
        </h3>
        {fromEnv ? (
          <p className="text-[var(--text-muted)]">
            {lang === 'zh'
              ? '当前密码由环境变量 CONCORD_WEB_SECRET 控制。如需修改请编辑 /etc/concord-server/env 或运行 concord-server reset-secret。'
              : 'Managed via CONCORD_WEB_SECRET environment variable. Edit /etc/concord-server/env or run concord-server reset-secret.'}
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
              <span>{lang === 'zh' ? '新密码（≥ 8 位）' : 'New Secret (min 8 chars)'}</span>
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
          {lang === 'zh' ? '数据备份、恢复与流量重置' : 'Backup, Restore & Maintenance'}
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
