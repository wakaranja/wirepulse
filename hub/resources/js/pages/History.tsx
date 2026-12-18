import { useEffect, useMemo, useState } from 'react';

import AppShell from '../components/AppShell';
import Inspector from '../components/Inspector';
import { MethodBadge } from '../components/Tables';
import { Badge, Button, Panel } from '../components/ui';
import { bytes, endpoint } from '../lib/format';
import type { Connection } from '../lib/live';

interface Props {
    devices: { id: string; name: string }[];
    historyHours: number;
}

interface LogRecord {
    id: number;
    ts_ms: number;
    device_id: string;
    device_name: string;
    kind: 'opened' | 'closed';
    connection_id: number;
    app: string;
    pid: number | null;
    transport: 'tcp' | 'udp';
    direction: 'outbound' | 'inbound';
    local_ip: string;
    local_port: number;
    remote_ip: string;
    remote_port: number;
    remote_host: string | null;
    remote_is_local: boolean;
    app_protocol: string | null;
    http_method: string | null;
    http_path: string | null;
    state: string | null;
    rx_bytes: number;
    tx_bytes: number;
    first_seen_ms: number;
    last_seen_ms: number;
}

interface Search {
    q: string;
    device: string;
    kind: string;
    protocol: string;
    method: string;
    direction: string;
    exposed: boolean;
    range: string;
}

const initial: Search = {
    q: '',
    device: 'all',
    kind: 'all',
    protocol: 'all',
    method: 'all',
    direction: 'all',
    exposed: false,
    range: 'all',
};

/** Every stored connection event, searchable and paged, newest first. */
export default function History({ devices, historyHours }: Props) {
    const [search, setSearch] = useState<Search>(initial);
    const [debounced, setDebounced] = useState(search);
    const [page, setPage] = useState(1);
    const [data, setData] = useState<{ rows: LogRecord[]; total: number; per_page: number } | null>(null);
    const [loading, setLoading] = useState(false);
    const [inspecting, setInspecting] = useState<LogRecord | null>(null);

    useEffect(() => {
        const timer = window.setTimeout(() => setDebounced(search), 300);
        return () => window.clearTimeout(timer);
    }, [search]);
    useEffect(() => setPage(1), [debounced]);

    const query = useMemo(() => {
        const params = new URLSearchParams({ page: String(page) });
        if (debounced.q.trim()) params.set('q', debounced.q.trim());
        for (const key of ['device', 'kind', 'protocol', 'method', 'direction'] as const) {
            if (debounced[key] !== 'all') params.set(key, debounced[key]);
        }
        if (debounced.exposed) params.set('exposed', 'true');
        if (debounced.range !== 'all') params.set('from_ms', String(Date.now() - Number(debounced.range) * 3_600_000));
        return params.toString();
    }, [debounced, page]);

    useEffect(() => {
        let active = true;
        setLoading(true);
        void fetch(`/history/logs?${query}`, { headers: { Accept: 'application/json' }, credentials: 'same-origin' })
            .then((r) => r.json())
            .then((json) => active && setData(json))
            .finally(() => active && setLoading(false));
        return () => {
            active = false;
        };
    }, [query]);

    const set = <K extends keyof Search>(key: K, value: Search[K]) => setSearch((s) => ({ ...s, [key]: value }));
    const pages = data ? Math.max(1, Math.ceil(data.total / data.per_page)) : 1;

    return (
        <AppShell>
            {() => (
                <main className="flex min-h-0 flex-1 flex-col gap-3 px-5 py-4">
                    <div className="flex items-baseline gap-3">
                        <h1 className="text-lg font-semibold">Connection history</h1>
                        <span className="text-sm text-muted">
                            Every connection opened and closed in the last {historyHours} hours. Older entries are
                            deleted automatically.
                        </span>
                    </div>

                    <Panel className="flex min-h-0 flex-1 flex-col">
                        <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
                            <input
                                value={search.q}
                                onChange={(e) => set('q', e.target.value)}
                                placeholder="Search app, device, host, IP, port, path…"
                                className="min-w-64 flex-1 rounded-lg border border-line bg-ink px-3 py-1.5 text-sm text-text outline-none placeholder:text-muted focus:border-pulse/60"
                            />
                            <Select
                                value={search.device}
                                onChange={(v) => set('device', v)}
                                options={[
                                    ['all', 'All devices'],
                                    ...devices.map((d) => [d.id, d.name] as [string, string]),
                                ]}
                            />
                            <Select
                                value={search.range}
                                onChange={(v) => set('range', v)}
                                options={[
                                    ['all', `Last ${historyHours} h`],
                                    ['1', 'Last hour'],
                                    ['6', 'Last 6 hours'],
                                    ['12', 'Last 12 hours'],
                                ]}
                            />
                            <Select
                                value={search.kind}
                                onChange={(v) => set('kind', v)}
                                options={[
                                    ['all', 'Opened and closed'],
                                    ['opened', 'Opened'],
                                    ['closed', 'Closed'],
                                ]}
                            />
                            <Select
                                value={search.protocol}
                                onChange={(v) => set('protocol', v)}
                                options={[
                                    ['all', 'All protocols'],
                                    ['http', 'HTTP'],
                                    ['tls', 'TLS / HTTPS'],
                                    ['quic', 'QUIC'],
                                    ['dns', 'DNS'],
                                    ['other', 'Other'],
                                ]}
                            />
                            <Select
                                value={search.method}
                                onChange={(v) => set('method', v)}
                                options={[
                                    ['all', 'Any method'],
                                    ['GET', 'GET'],
                                    ['POST', 'POST'],
                                    ['other', 'Other methods'],
                                ]}
                            />
                            <Select
                                value={search.direction}
                                onChange={(v) => set('direction', v)}
                                options={[
                                    ['all', 'In and out'],
                                    ['outbound', 'Outbound'],
                                    ['inbound', 'Inbound'],
                                ]}
                            />
                            <label className="flex items-center gap-1.5 text-xs text-soft">
                                <input
                                    type="checkbox"
                                    checked={search.exposed}
                                    onChange={(e) => set('exposed', e.target.checked)}
                                />
                                Plain HTTP to internet
                            </label>
                            <button
                                onClick={() => setSearch(initial)}
                                className="font-mono text-[11px] text-soft hover:text-pulse"
                            >
                                clear
                            </button>
                        </div>

                        <div className="min-h-0 flex-1 overflow-auto">
                            <table className="w-full table-fixed text-[13px]">
                                <colgroup>
                                    <col className="w-[12%]" />
                                    <col className="w-[7%]" />
                                    <col className="w-[12%]" />
                                    <col className="w-[12%]" />
                                    <col className="w-[31%]" />
                                    <col className="w-[14%]" />
                                    <col className="w-[12%]" />
                                </colgroup>
                                <thead>
                                    <tr>
                                        {[
                                            'Time',
                                            'Event',
                                            'Device',
                                            'App',
                                            'Remote / request',
                                            'Protocol',
                                            'Bytes',
                                        ].map((h, i) => (
                                            <th
                                                key={h}
                                                className={`sticky top-0 z-10 bg-panel px-3 py-2 text-left font-mono text-[10.5px] font-medium tracking-wider text-muted uppercase ${i === 6 ? 'text-right' : ''}`}
                                            >
                                                {h}
                                            </th>
                                        ))}
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-line/70">
                                    {data?.rows.map((r) => {
                                        const exposed = r.app_protocol === 'http' && !r.remote_is_local;
                                        return (
                                            <tr
                                                key={r.id}
                                                onClick={() => setInspecting(r)}
                                                className={`cursor-pointer hover:bg-raised ${exposed ? 'bg-danger/[0.06]' : ''}`}
                                            >
                                                <td className="px-3 py-1.5 font-mono text-xs text-muted">
                                                    {new Date(r.ts_ms).toLocaleString([], {
                                                        hour12: false,
                                                        month: 'short',
                                                        day: 'numeric',
                                                        hour: '2-digit',
                                                        minute: '2-digit',
                                                        second: '2-digit',
                                                    })}
                                                </td>
                                                <td className="px-3 py-1.5">
                                                    <Badge tone={r.kind === 'opened' ? 'pulse' : 'muted'}>
                                                        {r.kind === 'opened' ? 'open' : 'close'}
                                                    </Badge>
                                                </td>
                                                <td className="truncate px-3 py-1.5 text-soft">{r.device_name}</td>
                                                <td className="truncate px-3 py-1.5 text-soft">
                                                    {r.app}{' '}
                                                    <span className="font-mono text-[11px] text-muted">
                                                        {r.direction === 'inbound' ? '↙' : '↗'}
                                                    </span>
                                                </td>
                                                <td className="px-3 py-1.5">
                                                    <div
                                                        className={`truncate ${exposed ? 'text-danger' : 'text-text'}`}
                                                    >
                                                        {r.remote_host ?? r.remote_ip}
                                                    </div>
                                                    <div className="truncate font-mono text-[11px] text-muted">
                                                        {endpoint(r.remote_ip, r.remote_port)}
                                                        {r.http_method && (
                                                            <span className="ml-2 text-soft">
                                                                {r.http_method} {r.http_path}
                                                            </span>
                                                        )}
                                                    </div>
                                                </td>
                                                <td className="px-3 py-1.5">
                                                    <span className="inline-flex flex-wrap gap-1">
                                                        <Badge>{r.transport}</Badge>
                                                        {r.app_protocol && (
                                                            <Badge
                                                                tone={
                                                                    exposed
                                                                        ? 'danger'
                                                                        : r.app_protocol === 'tls' ||
                                                                            r.app_protocol === 'quic'
                                                                          ? 'pulse'
                                                                          : 'muted'
                                                                }
                                                            >
                                                                {r.app_protocol}
                                                            </Badge>
                                                        )}
                                                        {r.http_method && <MethodBadge method={r.http_method} />}
                                                    </span>
                                                </td>
                                                <td className="px-3 py-1.5 text-right font-mono text-xs text-soft">
                                                    {bytes(r.rx_bytes + r.tx_bytes)}
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                            {data && data.rows.length === 0 && (
                                <p className="py-16 text-center text-sm text-muted">No stored connections match.</p>
                            )}
                        </div>

                        <div className="flex items-center gap-3 border-t border-line px-3 py-2 font-mono text-xs text-muted">
                            <span>{data ? `${data.total.toLocaleString()} events` : 'Loading…'}</span>
                            {loading && <span className="text-pulse">updating…</span>}
                            <div className="ml-auto flex items-center gap-2">
                                <Button onClick={() => setPage((p) => Math.max(1, p - 1))} disabled={page <= 1}>
                                    ← Newer
                                </Button>
                                <span>
                                    page {page} of {pages}
                                </span>
                                <Button onClick={() => setPage((p) => Math.min(pages, p + 1))} disabled={page >= pages}>
                                    Older →
                                </Button>
                            </div>
                        </div>
                    </Panel>

                    {inspecting && (
                        <Inspector
                            key={inspecting.id}
                            deviceId={inspecting.device_id}
                            deviceName={inspecting.device_name}
                            connection={toConnection(inspecting)}
                            onClose={() => setInspecting(null)}
                        />
                    )}
                </main>
            )}
        </AppShell>
    );
}

function toConnection(r: LogRecord): Connection {
    return {
        id: r.connection_id,
        transport: r.transport,
        direction: r.direction,
        local_ip: r.local_ip,
        local_port: r.local_port,
        remote_ip: r.remote_ip,
        remote_port: r.remote_port,
        remote_host: r.remote_host,
        remote_is_local: r.remote_is_local,
        app_protocol: r.app_protocol,
        http_method: r.http_method,
        http_path: r.http_path,
        app: r.app,
        pid: r.pid,
        state: r.state,
        traffic: { rx_bps: 0, tx_bps: 0, rx_bytes: r.rx_bytes, tx_bytes: r.tx_bytes },
        first_seen_ms: r.first_seen_ms,
        last_seen_ms: r.last_seen_ms,
    };
}

function Select({
    value,
    onChange,
    options,
}: {
    value: string;
    onChange: (v: string) => void;
    options: [string, string][];
}) {
    return (
        <select
            value={value}
            onChange={(e) => onChange(e.target.value)}
            className="rounded-lg border border-line bg-ink px-2 py-1.5 text-xs text-soft outline-none focus:border-pulse/60"
        >
            {options.map(([v, label]) => (
                <option key={v} value={v}>
                    {label}
                </option>
            ))}
        </select>
    );
}
