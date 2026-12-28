import { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  Award,
  Gauge,
  Globe,
  Layers,
  Lock,
  LogOut,
  Moon,
  Route,
  Settings,
  Sun,
  Terminal,
} from 'lucide-react';
import { api, setUnauthorizedHandler } from './api';
import { I18nProvider, useI18n } from './i18n';
import { CertsPage } from './pages/CertsPage';
import { DashboardPage } from './pages/DashboardPage';
import { InboundsPage } from './pages/InboundsPage';
import { LogsPage } from './pages/LogsPage';
import { RoutingPage } from './pages/RoutingPage';
import { SettingsPage } from './pages/SettingsPage';
import { TuningPage } from './pages/TuningPage';
import type { AuthStatus } from './types';

function BrandHex() {
  return (
    <div className="w-9 h-9 rounded-xl bg-gradient-to-br from-[#4F6BED] to-[#10B981] flex items-center justify-center shadow-sm shrink-0">
      <svg viewBox="0 0 32 32" className="w-5 h-5" fill="none">
        <path
          d="M16 4L27 10.5V21.5L16 28L5 21.5V10.5L16 4Z"
          stroke="#fff"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
        <circle cx="16" cy="16" r="2.8" fill="#fff" />
      </svg>
    </div>
  );
}

function LoginScreen({ onSuccess }: { onSuccess: () => void }) {
  const { t } = useI18n();
  const [secret, setSecret] = useState('');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError('');
    setLoading(true);
    try {
      await api.login(secret);
      onSuccess();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Login failed');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="min-h-screen flex items-center justify-center p-4">
      <form onSubmit={submit} className="cs-card w-full max-w-sm p-7 space-y-5">
        <div className="flex flex-col items-center text-center gap-2.5">
          <BrandHex />
          <div>
            <h1 className="text-lg font-extrabold tracking-tight">{t('loginTitle')}</h1>
            <p className="text-xs text-[var(--text-muted)] mt-0.5">{t('loginSub')}</p>
          </div>
        </div>
        <div className="space-y-3">
          <div className="relative">
            <Lock className="w-4 h-4 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="password"
              autoFocus
              className="cs-input !pl-9"
              placeholder={t('loginPlaceholder')}
              value={secret}
              onChange={(e) => setSecret(e.target.value)}
            />
          </div>
          {error && <p className="text-xs text-rose-500 text-center">{error}</p>}
          <button
            disabled={loading || !secret}
            type="submit"
            className="w-full py-2.5 rounded-xl text-sm font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-50 text-white transition"
          >
            {loading ? '...' : t('loginBtn')}
          </button>
        </div>
      </form>
    </div>
  );
}

function Shell() {
  const { t, lang, setLang } = useI18n();
  const [auth, setAuth] = useState<AuthStatus | null>(null);
  const [tab, setTab] = useState('dashboard');
  const [dark, setDark] = useState(() => {
    const saved = localStorage.getItem('cs-theme');
    if (saved) return saved === 'dark';
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  });
  const [toast, setToast] = useState<{ msg: string; err?: boolean } | null>(null);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
    localStorage.setItem('cs-theme', dark ? 'dark' : 'light');
  }, [dark]);

  const notify = useCallback((msg: string, err?: boolean) => {
    setToast({ msg, err });
    setTimeout(() => setToast(null), 3500);
  }, []);

  const checkAuth = useCallback(async () => {
    try {
      const st = await api.authStatus();
      setAuth(st);
    } catch {
      setAuth({ authEnabled: true, authenticated: false, fromEnv: false, basePath: '' });
    }
  }, []);

  useEffect(() => {
    checkAuth();
    setUnauthorizedHandler(() => {
      setAuth((prev) => (prev ? { ...prev, authenticated: false } : prev));
    });
  }, [checkAuth]);

  if (!auth) {
    return (
      <div className="min-h-screen flex items-center justify-center text-sm text-[var(--text-muted)]">
        Loading Concord Server…
      </div>
    );
  }

  if (auth.authEnabled && !auth.authenticated) {
    return <LoginScreen onSuccess={checkAuth} />;
  }

  const navItems = [
    { key: 'dashboard', icon: Activity, label: t('dashboard') },
    { key: 'inbounds', icon: Layers, label: t('inbounds') },
    { key: 'certs', icon: Award, label: t('certs') },
    { key: 'tuning', icon: Gauge, label: t('tuning') },
    { key: 'routing', icon: Route, label: t('routing') },
    { key: 'logs', icon: Terminal, label: t('logs') },
    { key: 'settings', icon: Settings, label: t('settings') },
  ];

  return (
    <div className="min-h-screen flex flex-col md:flex-row">
      {/* Sidebar */}
      <aside className="md:w-60 md:shrink-0 md:border-r border-b md:border-b-0 border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 flex flex-col justify-between gap-4">
        <div className="space-y-5">
          <div className="flex items-center gap-3 px-1">
            <BrandHex />
            <div className="min-w-0">
              <div className="font-extrabold text-sm tracking-tight truncate">Concord Server</div>
              <div className="text-[11px] text-[var(--text-muted)] truncate">{t('brandSub')}</div>
            </div>
          </div>

          <nav className="flex md:flex-col gap-1 overflow-x-auto pb-1 md:pb-0">
            {navItems.map(({ key, icon: Icon, label }) => {
              const active = tab === key;
              return (
                <button
                  key={key}
                  onClick={() => setTab(key)}
                  className={`inline-flex items-center gap-2.5 px-3 py-2.5 rounded-xl text-xs font-semibold whitespace-nowrap transition ${
                    active
                      ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
                      : 'text-[var(--text-secondary)] hover:bg-[var(--bg-tonal)]'
                  }`}
                >
                  <Icon className="w-4 h-4 shrink-0" />
                  {label}
                </button>
              );
            })}
          </nav>
        </div>

        <div className="hidden md:flex items-center justify-between pt-3 border-t border-[var(--border-subtle)]">
          <div className="flex gap-1">
            <button
              onClick={() => setDark((d) => !d)}
              className="p-2 rounded-xl hover:bg-[var(--bg-tonal)] text-[var(--text-secondary)]"
              title="Toggle Theme"
            >
              {dark ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
            </button>
            <button
              onClick={() => setLang(lang === 'zh' ? 'en' : 'zh')}
              className="p-2 rounded-xl hover:bg-[var(--bg-tonal)] text-[var(--text-secondary)] inline-flex items-center gap-1 text-xs font-semibold"
              title="Switch Language"
            >
              <Globe className="w-4 h-4" />
              {lang === 'zh' ? 'EN' : '中'}
            </button>
          </div>
          {auth.authEnabled && (
            <button
              onClick={async () => {
                await api.logout().catch(() => undefined);
                setAuth({ ...auth, authenticated: false });
              }}
              className="p-2 rounded-xl hover:bg-rose-500/10 text-rose-500"
              title={t('logout')}
            >
              <LogOut className="w-4 h-4" />
            </button>
          )}
        </div>
      </aside>

      {/* Main Content */}
      <main className="flex-1 min-w-0 p-4 sm:p-6 max-w-6xl w-full mx-auto">
        {tab === 'dashboard' && <DashboardPage onNavigate={setTab} notify={notify} />}
        {tab === 'inbounds' && <InboundsPage notify={notify} />}
        {tab === 'certs' && <CertsPage notify={notify} />}
        {tab === 'tuning' && <TuningPage notify={notify} />}
        {tab === 'routing' && <RoutingPage notify={notify} />}
        {tab === 'logs' && <LogsPage notify={notify} />}
        {tab === 'settings' && <SettingsPage notify={notify} />}
      </main>

      {toast && (
        <div
          className={`fixed bottom-5 right-5 z-50 px-4 py-2.5 rounded-xl text-xs font-semibold shadow-lg ${
            toast.err ? 'bg-rose-600 text-white' : 'bg-slate-900 dark:bg-slate-100 text-white dark:text-slate-900'
          }`}
        >
          {toast.msg}
        </div>
      )}
    </div>
  );
}

export default function App() {
  return (
    <I18nProvider>
      <Shell />
    </I18nProvider>
  );
}
