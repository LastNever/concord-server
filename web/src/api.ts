import type {
  AuthStatus,
  CertView,
  ClientExport,
  CoreStatus,
  CoreUpdateInfo,
  FirewallActionResult,
  FirewallGuide,
  Inbound,
  KernelTuningStatus,
  OverviewResponse,
  PanelUpdateInfo,
  ServerSettings,
} from './types';

declare global {
  interface Window {
    __CONCORD_BASE_PATH__?: string;
  }
}

export function getBasePath(): string {
  const raw = window.__CONCORD_BASE_PATH__ ?? '';
  return raw.replace(/\/+$/, '');
}

export function buildPanelUrl(host: string, scheme = 'https:'): string {
  const normalizedScheme = scheme.endsWith(':') ? scheme : `${scheme}:`;
  const cleanHost = (host || window.location.hostname).trim().replace(/^\[|\]$/g, '');
  const formattedHost = cleanHost.includes(':') ? `[${cleanHost}]` : cleanHost;
  const port = window.location.port ? `:${window.location.port}` : '';
  return `${normalizedScheme}//${formattedHost}${port}${getBasePath()}/`;
}

let onUnauthorized: (() => void) | null = null;
export function setUnauthorizedHandler(fn: () => void) {
  onUnauthorized = fn;
}

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const url = `${getBasePath()}${path}`;
  const res = await fetch(url, {
    credentials: 'include',
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
    ...init,
  });
  if (res.status === 401) {
    onUnauthorized?.();
    throw new Error('Unauthorized');
  }
  const text = await res.text();
  let data: unknown = {};
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = { raw: text };
    }
  }
  if (!res.ok) {
    const errMsg =
      typeof data === 'object' && data && 'error' in data
        ? String((data as { error: unknown }).error)
        : `HTTP ${res.status}`;
    throw new Error(errMsg);
  }
  return data as T;
}

export const api = {
  authStatus: () => req<AuthStatus>('/api/auth/status'),
  login: (secret: string) =>
    req<{ ok: boolean; token: string }>('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify({ secret }),
    }),
  logout: () => req<{ ok: boolean }>('/api/auth/logout', { method: 'POST' }),
  updateSecret: (currentSecret: string, newSecret: string) =>
    req<{ ok: boolean }>('/api/auth/secret', {
      method: 'PUT',
      body: JSON.stringify({ currentSecret, newSecret }),
    }),

  overview: () => req<OverviewResponse>('/api/overview'),
  listInbounds: () =>
    req<{
      inbounds: Inbound[];
      publicHost: string;
      appliedCertDomain: string;
      appliedDomain: string;
      detectedIpv6: string;
    }>('/api/inbounds'),
  createInbound: (
    inb: Inbound,
    opts?: { alsoIpv6?: boolean; ipv6Port?: string; ipv6Host?: string }
  ) => {
    const params = new URLSearchParams();
    if (opts?.alsoIpv6) params.set('alsoIpv6', 'true');
    if (opts?.ipv6Port?.trim()) params.set('ipv6Port', opts.ipv6Port.trim());
    if (opts?.ipv6Host?.trim()) params.set('ipv6Host', opts.ipv6Host.trim());
    const qs = params.toString();
    return req<{
      inbound: Inbound;
      ipv6Inbound?: Inbound | null;
      reloaded: boolean;
      reloadError: string;
      firewall?: FirewallActionResult;
    }>(`/api/inbounds${qs ? `?${qs}` : ''}`, {
      method: 'POST',
      body: JSON.stringify(inb),
    });
  },
  updateInbound: (id: string, inb: Inbound) =>
    req<{
      inbound: Inbound;
      reloaded: boolean;
      reloadError: string;
      firewall?: FirewallActionResult;
    }>(`/api/inbounds/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(inb) }),
  deleteInbound: (id: string) =>
    req<{
      ok: boolean;
      reloaded: boolean;
      reloadError: string;
      firewall?: FirewallActionResult;
    }>(`/api/inbounds/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  toggleInbound: (id: string) =>
    req<{
      inbound: Inbound;
      reloaded: boolean;
      reloadError: string;
      firewall?: FirewallActionResult;
    }>(`/api/inbounds/${encodeURIComponent(id)}/toggle`, { method: 'POST' }),
  exportInbound: (id: string) =>
    req<{ exports: ClientExport[] }>(`/api/inbounds/${encodeURIComponent(id)}/export`),

  genReality: () =>
    req<{ privateKey: string; publicKey: string; shortId: string }>('/api/crypto/reality', {
      method: 'POST',
    }),
  genUuid: () => req<{ uuid: string }>('/api/crypto/uuid', { method: 'POST' }),
  genPassword: (cipher = '', length = 24) =>
    req<{ password: string }>('/api/crypto/password', {
      method: 'POST',
      body: JSON.stringify({ cipher, length }),
    }),

  listCerts: () =>
    req<{
      certs: CertView[];
      acmeAvailable: boolean;
      appliedCertDomain: string;
      appliedDomain: string;
    }>('/api/certs'),
  issueAcme: (payload: {
    domain: string;
    mode: 'acme-http' | 'acme-dns';
    email: string;
    dnsProvider: string;
    dnsEnv: Record<string, string>;
    ca: string;
    autoRenew: boolean;
  }) => req<{ cert: CertView }>('/api/certs/acme', { method: 'POST', body: JSON.stringify(payload) }),
  linkLocalCert: (payload: {
    domain: string;
    sourceCertPath: string;
    sourceKeyPath: string;
  }) =>
    req<{ cert: CertView }>('/api/certs/local-sync', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  saveManualCert: (payload: { domain: string; certPem: string; keyPem: string }) =>
    req<{ cert: CertView }>('/api/certs/manual', { method: 'POST', body: JSON.stringify(payload) }),
  createSelfSigned: (domain: string) =>
    req<{ cert: CertView }>('/api/certs/self-signed', {
      method: 'POST',
      body: JSON.stringify({ domain }),
    }),
  applyCert: (domain: string, prefix = '', panel = true) =>
    req<{
      ok: boolean;
      panelSwitched?: boolean;
      panelSwitchError?: string;
      panelEffectiveMode?: string;
      appliedCertDomain: string;
      appliedDomain: string;
      updatedInbounds: number;
      reloaded: boolean;
      reloadError: string;
    }>(`/api/certs/${encodeURIComponent(domain)}/apply`, {
      method: 'POST',
      body: JSON.stringify({ prefix, panel }),
    }),
  panelTls: () =>
    req<{
      effectiveMode: string;
      settingMode: string;
      settingDomain: string;
      envExplicit: boolean;
      appliedCertDomain: string;
      appliedDomain: string;
      basePath?: string;
      webPort?: number;
      detectedIpv4?: string;
      cert: { subject: string; issuer: string; isSelfSigned?: boolean; daysRemaining?: number } | null;
    }>('/api/panel-tls'),
  setPanelTls: (mode: string, domain = '') =>
    req<{ ok: boolean; effectiveMode?: string; switched: boolean; needsRestart: boolean }>('/api/panel-tls', {
      method: 'PUT',
      body: JSON.stringify({ mode, domain }),
    }),
  unapplyCert: () => req<{ ok: boolean }>('/api/certs/unapply', { method: 'POST' }),
  renewCert: (domain: string) =>
    req<{ cert: CertView }>(`/api/certs/${encodeURIComponent(domain)}/renew`, { method: 'POST' }),
  deleteCert: (domain: string) =>
    req<{ ok: boolean }>(`/api/certs/${encodeURIComponent(domain)}`, { method: 'DELETE' }),

  applyBbr: () => req<{ ok: boolean; tuning: KernelTuningStatus }>('/api/system/bbr', { method: 'POST' }),
  disableBbr: () => req<{ ok: boolean; tuning: KernelTuningStatus }>('/api/system/bbr', { method: 'DELETE' }),
  firewall: () => req<FirewallGuide>('/api/system/firewall'),
  applyPortHopping: () =>
    req<{ ok: boolean; applied: string[] }>('/api/system/port-hopping', { method: 'POST' }),

  getSettings: () =>
    req<{
      settings: ServerSettings;
      basePath: string;
      bindHost: string;
      webPort: number;
      fromEnv: boolean;
    }>('/api/settings'),
  updateSettings: (settings: ServerSettings) =>
    req<{ settings: ServerSettings; reloaded: boolean; reloadError: string }>('/api/settings', {
      method: 'PUT',
      body: JSON.stringify(settings),
    }),
  rotateSubToken: () =>
    req<{ subToken: string }>('/api/settings/rotate-sub-token', { method: 'POST' }),
  resetTraffic: () => req<{ ok: boolean }>('/api/traffic/reset', { method: 'POST' }),

  reloadCore: () => req<{ ok: boolean; error: string; status: CoreStatus }>('/api/core/reload', { method: 'POST' }),
  restartCore: () => req<{ ok: boolean; error: string; status: CoreStatus }>('/api/core/restart', { method: 'POST' }),
  checkCoreUpdate: (proxy = '', mirror = '') => {
    const params = new URLSearchParams();
    if (proxy.trim()) params.set('proxy', proxy.trim());
    if (mirror.trim()) params.set('mirror', mirror.trim());
    const qs = params.toString();
    return req<CoreUpdateInfo>(`/api/core/update-check${qs ? `?${qs}` : ''}`);
  },
  upgradeCore: (payload: { version?: string; proxy?: string; mirror?: string } = {}) =>
    req<{
      ok: boolean;
      previousVersion: string;
      newVersion: string;
      assetName: string;
      sha256: string;
      corePath: string;
    }>('/api/core/upgrade', { method: 'POST', body: JSON.stringify(payload) }),
  checkPanelUpdate: (proxy = '', mirror = '') => {
    const params = new URLSearchParams();
    if (proxy.trim()) params.set('proxy', proxy.trim());
    if (mirror.trim()) params.set('mirror', mirror.trim());
    const qs = params.toString();
    return req<PanelUpdateInfo>(`/api/panel/update-check${qs ? `?${qs}` : ''}`);
  },
  upgradePanel: (payload: { version?: string; proxy?: string; mirror?: string } = {}) =>
    req<{
      ok: boolean;
      previousVersion: string;
      newVersion: string;
      assetName: string;
      sha256: string;
      corePath: string;
    }>('/api/panel/upgrade', { method: 'POST', body: JSON.stringify(payload) }),
  coreConfig: () => req<{ yaml: string }>('/api/core/config'),
  coreLogs: () => req<{ lines: string[] }>('/api/core/logs'),
  connections: () =>
    req<{
      downloadTotal?: number;
      uploadTotal?: number;
      connections?: Array<{
        id: string;
        upload: number;
        download: number;
        start: string;
        rule: string;
        chains: string[];
        metadata: {
          network: string;
          type: string;
          sourceIP: string;
          destinationIP: string;
          host: string;
          destinationPort: string;
          inboundName?: string;
          inboundUser?: string;
        };
      }>;
    }>('/api/core/connections'),
  closeConnection: (id: string) =>
    req<void>(`/api/core/connections/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  closeAllConnections: () => req<void>('/api/core/connections', { method: 'DELETE' }),

  backupUrl: () => `${getBasePath()}/api/backup`,
  restoreBackup: (json: unknown) =>
    req<{ ok: boolean; reloaded: boolean; reloadError: string }>('/api/restore', {
      method: 'POST',
      body: JSON.stringify(json),
    }),
};

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val < 10 && idx > 0 ? val.toFixed(2) : val < 100 && idx > 0 ? val.toFixed(1) : Math.round(val)} ${units[idx]}`;
}

export function formatUptime(seconds: number): string {
  if (!seconds || seconds < 0) return '0m';
  const d = Math.floor(seconds / 86400);
  const h = Math.floor((seconds % 86400) / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (d > 0) return `${d}d ${h}h ${m}m`;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}
