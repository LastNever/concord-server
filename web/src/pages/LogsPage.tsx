import { useEffect, useState } from 'react';
import { FileCode2, RefreshCw, Terminal, Trash2, Wifi } from 'lucide-react';
import { api, formatBytes } from '../api';
import { useI18n } from '../i18n';

export function LogsPage({ notify }: { notify: (msg: string, err?: boolean) => void }) {
  const { lang } = useI18n();
  const [subTab, setSubTab] = useState<'connections' | 'logs' | 'config'>('connections');
  const [conns, setConns] = useState<
    Array<{
      id: string;
      upload: number;
      download: number;
      rule: string;
      chains: string[];
      metadata: {
        network: string;
        sourceIP: string;
        host: string;
        destinationIP: string;
        destinationPort: string;
        inboundName?: string;
        inboundUser?: string;
      };
    }>
  >([]);
  const [logs, setLogs] = useState<string[]>([]);
  const [configYaml, setConfigYaml] = useState('');

  const load = async () => {
    try {
      if (subTab === 'connections') {
        const res = await api.connections();
        setConns(res.connections ?? []);
      } else if (subTab === 'logs') {
        const res = await api.coreLogs();
        setLogs(res.lines ?? []);
      } else {
        const res = await api.coreConfig();
        setConfigYaml(res.yaml ?? '');
      }
    } catch {
      // core might be stopped
    }
  };

  useEffect(() => {
    load();
    if (subTab === 'connections' || subTab === 'logs') {
      const t = setInterval(load, 3000);
      return () => clearInterval(t);
    }
  }, [subTab]);

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between flex-wrap gap-2">
        <div className="flex gap-2 text-xs">
          {(
            [
              ['connections', Wifi, lang === 'zh' ? '活跃连接' : 'Connections'],
              ['logs', Terminal, lang === 'zh' ? '核心日志' : 'Core Logs'],
              ['config', FileCode2, lang === 'zh' ? '生成配置预览' : 'Active YAML'],
            ] as const
          ).map(([k, Icon, label]) => (
            <button
              key={k}
              onClick={() => setSubTab(k)}
              className={`inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl font-semibold transition ${
                subTab === k
                  ? 'bg-[var(--accent)] text-white'
                  : 'bg-[var(--bg-surface)] border border-[var(--border-subtle)]'
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              {label}
            </button>
          ))}
        </div>

        <div className="flex gap-2">
          {subTab === 'connections' && conns.length > 0 && (
            <button
              onClick={async () => {
                await api.closeAllConnections().catch(() => undefined);
                notify(lang === 'zh' ? '已断开全部活跃连接' : 'Closed all connections');
                load();
              }}
              className="inline-flex items-center gap-1 px-3 py-1.5 rounded-xl text-xs font-semibold bg-rose-500/15 text-rose-500"
            >
              <Trash2 className="w-3.5 h-3.5" />
              {lang === 'zh' ? '断开全部' : 'Close All'}
            </button>
          )}
          <button
            onClick={load}
            className="inline-flex items-center gap-1 px-3 py-1.5 rounded-xl text-xs font-semibold bg-[var(--bg-tonal)]"
          >
            <RefreshCw className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {subTab === 'connections' && (
        <div className="cs-card p-4 overflow-x-auto">
          {conns.length === 0 ? (
            <div className="py-10 text-center text-xs text-[var(--text-muted)]">
              {lang === 'zh' ? '当前无活跃代理连接' : 'No active connections'}
            </div>
          ) : (
            <table className="w-full text-xs text-left">
              <thead className="text-[var(--text-muted)] border-b border-[var(--border-subtle)]">
                <tr>
                  <th className="py-2 pr-3">Inbound / User</th>
                  <th className="py-2 pr-3">Target</th>
                  <th className="py-2 pr-3">Net</th>
                  <th className="py-2 pr-3">Traffic</th>
                  <th className="py-2 pr-3">Chain</th>
                  <th className="py-2"></th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)] font-mono">
                {conns.map((c) => (
                  <tr key={c.id}>
                    <td className="py-2 pr-3">
                      {c.metadata.inboundName || '—'}
                      {c.metadata.inboundUser ? ` (${c.metadata.inboundUser})` : ''}
                    </td>
                    <td className="py-2 pr-3">
                      {(c.metadata.host || c.metadata.destinationIP) + ':' + c.metadata.destinationPort}
                    </td>
                    <td className="py-2 pr-3 uppercase">{c.metadata.network}</td>
                    <td className="py-2 pr-3 tabular-nums">
                      ↑{formatBytes(c.upload)} ↓{formatBytes(c.download)}
                    </td>
                    <td className="py-2 pr-3">{c.chains.join(' → ')}</td>
                    <td className="py-2 text-right">
                      <button
                        onClick={async () => {
                          await api.closeConnection(c.id).catch(() => undefined);
                          load();
                        }}
                        className="text-rose-500 hover:underline font-sans"
                      >
                        ×
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {subTab === 'logs' && (
        <div className="cs-card p-4">
          <pre className="text-[11px] font-mono leading-relaxed max-h-[65vh] overflow-auto whitespace-pre-wrap text-[var(--text-secondary)]">
            {logs.length > 0
              ? logs.join('\n')
              : lang === 'zh'
              ? '(暂无核心输出日志)'
              : '(No core log output yet)'}
          </pre>
        </div>
      )}

      {subTab === 'config' && (
        <div className="cs-card p-4">
          <pre className="text-[11px] font-mono leading-relaxed max-h-[65vh] overflow-auto text-[var(--text-secondary)]">
            {configYaml || '# Empty'}
          </pre>
        </div>
      )}
    </div>
  );
}
