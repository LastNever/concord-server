import { createContext, useContext, useState, type ReactNode } from 'react';

export type Lang = 'zh' | 'en';

const dict = {
  zh: {
    brandSub: '轻量 Rust 代理服务端',
    dashboard: '仪表盘',
    inbounds: '入站节点',
    certs: '证书与续期',
    tuning: '网络与加速',
    routing: '分流与订阅',
    logs: '连接与日志',
    settings: '系统设置',
    logout: '退出登录',
    loginTitle: '登录 Concord Server',
    loginSub: '输入面板管理密钥以继续',
    loginPlaceholder: '请输入 Panel Secret',
    loginBtn: '进入面板',
    coreRunning: '核心运行中',
    coreStopped: '核心已停止',
    reload: '热重载',
    restart: '重启核心',
    memoryFootprint: 'Rust 内存占用',
    systemMemory: '主机内存 / Swap',
    bbrStatus: 'BBR 拥塞控制',
    totalTraffic: '累计转发流量',
    activeInbounds: '已启用入站',
    addInbound: '新建入站',
    quickPreset: '推荐一键模板',
    shareAndQr: '分享 / 二维码',
    edit: '编辑',
    delete: '删除',
    save: '保存并应用',
    cancel: '取消',
    copy: '复制',
    copied: '已复制',
    enabled: '运行中',
    disabled: '已停用',
    applyBbr: '一键开启 BBR + QUIC 调优',
    bbrOptimal: 'BBR 已开启',
    bbrNotEnabled: '未启用 BBR',
    renewNow: '立即续期',
    issueCert: '申请 / 添加证书',
    noInbounds: '尚未创建入站节点',
    noInboundsHint: '点击右上角「新建入站」，推荐优先部署 VLESS + Reality 或 Hysteria2。',
  },
  en: {
    brandSub: 'Ultra-Lightweight Rust Proxy Server',
    dashboard: 'Dashboard',
    inbounds: 'Inbounds',
    certs: 'Certificates',
    tuning: 'BBR & Network',
    routing: 'Routing & Sub',
    logs: 'Connections & Logs',
    settings: 'Settings',
    logout: 'Sign Out',
    loginTitle: 'Sign in to Concord Server',
    loginSub: 'Enter your panel secret to continue',
    loginPlaceholder: 'Panel Secret',
    loginBtn: 'Unlock Panel',
    coreRunning: 'Core Running',
    coreStopped: 'Core Stopped',
    reload: 'Hot Reload',
    restart: 'Restart Core',
    memoryFootprint: 'Rust RSS Footprint',
    systemMemory: 'Host RAM / Swap',
    bbrStatus: 'BBR Congestion',
    totalTraffic: 'Cumulative Traffic',
    activeInbounds: 'Active Inbounds',
    addInbound: 'New Inbound',
    quickPreset: 'Quick Presets',
    shareAndQr: 'Share / QR',
    edit: 'Edit',
    delete: 'Delete',
    save: 'Save & Apply',
    cancel: 'Cancel',
    copy: 'Copy',
    copied: 'Copied',
    enabled: 'Active',
    disabled: 'Disabled',
    applyBbr: 'Enable BBR + QUIC Tuning',
    bbrOptimal: 'BBR Active',
    bbrNotEnabled: 'BBR Inactive',
    renewNow: 'Renew Now',
    issueCert: 'Add / Issue Cert',
    noInbounds: 'No inbound nodes yet',
    noInboundsHint: 'Click "New Inbound" to create a VLESS + Reality or Hysteria2 node in seconds.',
  },
} as const;

type Keys = keyof typeof dict.zh;

const I18nCtx = createContext<{
  lang: Lang;
  setLang: (l: Lang) => void;
  t: (k: Keys) => string;
}>({
  lang: 'zh',
  setLang: () => undefined,
  t: (k) => dict.zh[k],
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(() => {
    const saved = localStorage.getItem('cs-lang');
    return saved === 'en' ? 'en' : 'zh';
  });
  const setLang = (l: Lang) => {
    setLangState(l);
    localStorage.setItem('cs-lang', l);
  };
  return (
    <I18nCtx.Provider value={{ lang, setLang, t: (k) => dict[lang][k] }}>
      {children}
    </I18nCtx.Provider>
  );
}

export function useI18n() {
  return useContext(I18nCtx);
}
