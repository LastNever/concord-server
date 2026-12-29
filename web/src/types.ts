export type ProtocolType =
  | 'vless'
  | 'hysteria2'
  | 'tuic'
  | 'anytls'
  | 'trojan'
  | 'shadowsocks'
  | 'vmess'
  | 'naive';

export interface InboundUser {
  username: string;
  uuid?: string;
  password?: string;
  flow?: string;
  alter_id?: number;
}

export interface RealityConfig {
  enabled: boolean;
  dest: string;
  serverNames: string[];
  privateKey: string;
  publicKey: string;
  shortIds: string[];
  maxTimeDifference: number;
  fingerprint: string;
}

export interface ShadowTlsConfig {
  enabled: boolean;
  version: number;
  password: string;
  handshakeDest: string;
  strictMode: boolean;
}

export interface Inbound {
  id: string;
  name: string;
  remark: string;
  protocol: ProtocolType;
  enabled: boolean;
  ipFamily?: string;
  listen: string;
  port: string;
  portHopping: string;
  publicHost: string;
  tlsDomain: string;
  tlsSni?: string;
  tlsEnabled: boolean;
  skipCertVerify: boolean;
  alpn: string[];
  transport: string;
  wsPath: string;
  grpcServiceName: string;
  xhttpPath: string;
  xhttpHost: string;
  xhttpMode: string;
  reality?: RealityConfig | null;
  cipher: string;
  password: string;
  udp: boolean;
  shadowTls?: ShadowTlsConfig | null;
  obfs: string;
  obfsPassword: string;
  upMbps: string;
  downMbps: string;
  ignoreClientBandwidth: boolean;
  masquerade: string;
  congestionController: string;
  bbrProfile: string;
  paddingScheme: string;
  networks: string[];
  allowInsecure: boolean;
  users: InboundUser[];
  createdAt: string;
  updatedAt: string;
}

export interface ClientExport {
  inboundId: string;
  name: string;
  protocol: string;
  username: string;
  uri: string;
  clashYaml: string;
}

export interface CertInfo {
  subject: string;
  issuer: string;
  sans: string[];
  notBefore?: string;
  notAfter?: string;
  daysRemaining: number;
  isSelfSigned: boolean;
  expired: boolean;
  isWildcard?: boolean;
  wildcardBase?: string;
}

export interface CertView {
  id: string;
  domain: string;
  provider: string;
  dnsProvider: string;
  autoRenew: boolean;
  email: string;
  sourceCertPath?: string;
  sourceKeyPath?: string;
  createdAt: string;
  lastRenewedAt?: string;
  lastError: string;
  exists: boolean;
  certPath: string;
  keyPath: string;
  info?: CertInfo;
}

export interface FirewallActionResult {
  managed: boolean;
  backend: string;
  opened: string[];
  closed: string[];
  warnings: string[];
  cloudHint: boolean;
}

export interface PanelUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  publishedAt: string;
  releaseUrl: string;
  releaseNotes: string;
  assetName: string;
  assetSize: number;
  canSelfUpgrade: boolean;
}

export interface KernelTuningStatus {
  congestionControl: string;
  availableCongestion: string[];
  bbrEnabled: boolean;
  defaultQdisc: string;
  rmemMax: number;
  wmemMax: number;
  tcpFastopen: number;
  ipForward: boolean;
  quicBuffersOptimal: boolean;
  canModifySysctl: boolean;
}

export interface SystemMetrics {
  os: string;
  arch: string;
  kernel: string;
  hostname: string;
  uptimeSeconds: number;
  cpuCores: number;
  loadAvg: [number, number, number];
  memTotalBytes: number;
  memAvailableBytes: number;
  memUsedBytes: number;
  swapTotalBytes: number;
  swapUsedBytes: number;
  netRxBytes: number;
  netTxBytes: number;
  ipv6Addresses?: string[];
  isRoot: boolean;
  tuning: KernelTuningStatus;
}

export interface CoreStatus {
  running: boolean;
  pid: number;
  startedAt?: string;
  uptimeSeconds: number;
  restartCount: number;
  concordVersion: string;
  controlVersion: string;
  coreAddr: string;
  memoryRssBytes: number;
  controlRssBytes: number;
  activeInbounds: number;
  lastError?: string;
  lastCheck?: {
    ok: boolean;
    error: string;
    warnings: Array<{ level: string; code: string; path: string; message: string }>;
  };
}

export interface OverviewResponse {
  core: CoreStatus;
  system: SystemMetrics;
  traffic: {
    uploadBytes: number;
    downloadBytes: number;
    updatedAt?: string;
  };
  inboundsTotal: number;
  inboundsEnabled: number;
  certsTotal: number;
  acmeAvailable: boolean;
  basePath: string;
  bindHost: string;
  webPort: number;
  serverName: string;
  publicHost: string;
  appliedCertDomain?: string;
  appliedDomain?: string;
}

export interface ServerSettings {
  serverName: string;
  publicHost: string;
  appliedCertDomain: string;
  appliedDomain: string;
  panelTlsMode: string;
  panelTlsDomain: string;
  logLevel: string;
  ipv6: boolean;
  subEnabled: boolean;
  subAllowHttp?: boolean;
  subToken: string;
  autoManageFirewall: boolean;
  autoUpdatePanel: boolean;
  autoUpdateCore: boolean;
  autoUpdateIntervalHours: number;
  updateMirror: string;
  updateProxy: string;
  routing: {
    blockPrivateIps: boolean;
    blockSmtp: boolean;
    upstreamProxy: {
      enabled: boolean;
      name: string;
      proxyType: string;
      server: string;
      port: number;
      username: string;
      password: string;
      domains: string[];
    };
    customRules: string[];
  };
}

export interface FirewallGuide {
  ports: Array<{
    name: string;
    protocol: string;
    listen: string;
    port: string;
    l4Proto: string;
    portHopping: string;
    exposed: boolean;
  }>;
  ufwCommands: string[];
  nftCommands: string[];
  iptablesCommands: string[];
  portHoppingCommands: string[];
}

export interface CoreUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  publishedAt: string;
  releaseUrl: string;
  releaseNotes: string;
  assetName: string;
  assetSize: number;
  corePath: string;
  persisted: boolean;
}

export interface AuthStatus {
  authEnabled: boolean;
  authenticated: boolean;
  fromEnv: boolean;
  basePath: string;
}
