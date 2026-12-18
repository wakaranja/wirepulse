import { ago, bytes, clock, endpoint, rate } from '../lib/format';
import { type Connection, type LogEntry, isExposedHttp } from '../lib/live';
import { Badge } from './ui';

function Protocol({ c }: { c: Connection }) {
    const exposed = isExposedHttp(c);
    return (
        <span className="inline-flex flex-wrap items-center gap-1">
            <Badge>{c.transport}</Badge>
            {c.app_protocol && (
                <Badge
                    tone={
                        exposed
                            ? 'danger'
                            : c.app_protocol === 'http'
                              ? 'warn'
                              : c.app_protocol === 'tls' || c.app_protocol === 'quic'
                                ? 'pulse'
                                : 'muted'
                    }
                >
                    {c.app_protocol}
                </Badge>
            )}
            {c.http_method && <MethodBadge method={c.http_method} />}
        </span>
    );
}

export function MethodBadge({ method }: { method: string }) {
    return <Badge tone={method === 'GET' ? 'pulse' : method === 'POST' ? 'cyan' : 'warn'}>{method}</Badge>;
}

function Remote({ c }: { c: Connection }) {
    return (
        <div className="min-w-0">
            <div className={`truncate ${isExposedHttp(c) ? 'text-danger' : 'text-text'}`}>
                {c.remote_host ?? c.remote_ip}
            </div>
            <div className="truncate font-mono text-[11px] text-muted">
                {endpoint(c.remote_ip, c.remote_port)}
                {c.remote_is_local && <span className="ml-1.5 text-pulse-dim">local</span>}
            </div>
            {c.http_method && (
                <div
                    className="truncate font-mono text-[11px] text-soft"
                    title={`${c.http_method} ${c.http_path ?? ''}`}
                >
                    {c.http_method} {c.http_path}
                </div>
            )}
        </div>
    );
}

const th =
    'sticky top-0 z-10 bg-panel px-3 py-2 text-left font-mono text-[10.5px] font-medium tracking-wider text-muted uppercase';
const td = 'px-3 py-1.5 align-middle';

export function ConnectionsTable({
    connections,
    now,
    onApp,
    onInspect,
    selected,
}: {
    connections: Connection[];
    now: number;
    onApp?: (app: string) => void;
    onInspect?: (connection: Connection) => void;
    selected?: number | null;
}) {
    if (!connections.length) return <Empty>No open connections match.</Empty>;
    return (
        <table className="w-full table-fixed text-[13px]">
            <colgroup>
                <col className="w-[15%]" />
                <col className="w-[6%]" />
                <col className="w-[26%]" />
                <col className="w-[13%]" />
                <col className="w-[10%]" />
                <col className="w-[10%]" />
                <col className="w-[10%]" />
                <col className="w-[10%]" />
            </colgroup>
            <thead>
                <tr>
                    <th className={th}>App</th>
                    <th className={th}>Dir</th>
                    <th className={th}>Remote</th>
                    <th className={th}>Protocol</th>
                    <th className={`${th} text-right`}>Down</th>
                    <th className={`${th} text-right`}>Up</th>
                    <th className={`${th} text-right`}>Total</th>
                    <th className={`${th} text-right`}>Age / state</th>
                </tr>
            </thead>
            <tbody className="divide-y divide-line/70">
                {connections.map((c) => (
                    <tr
                        key={c.id}
                        onClick={() => onInspect?.(c)}
                        title="Show connection details and captured data"
                        className={`cursor-pointer hover:bg-raised ${isExposedHttp(c) ? 'bg-danger/[0.06]' : ''} ${
                            selected === c.id ? 'outline outline-1 -outline-offset-1 outline-pulse/60' : ''
                        }`}
                    >
                        <td className={td}>
                            <button
                                onClick={(event) => {
                                    event.stopPropagation();
                                    onApp?.(c.app);
                                }}
                                className="block max-w-full truncate text-left text-soft hover:text-pulse"
                            >
                                {c.app}
                            </button>
                            <div className="font-mono text-[11px] text-muted">{c.pid ? `pid ${c.pid}` : '—'}</div>
                        </td>
                        <td className={td}>
                            <span
                                className={`font-mono text-xs ${c.direction === 'inbound' ? 'text-warn' : 'text-soft'}`}
                                title={c.direction}
                            >
                                {c.direction === 'inbound' ? '↙ in' : '↗ out'}
                            </span>
                        </td>
                        <td className={td}>
                            <Remote c={c} />
                        </td>
                        <td className={td}>
                            <Protocol c={c} />
                        </td>
                        <td className={`${td} text-right font-mono text-xs text-pulse`}>
                            {c.traffic.rx_bps ? rate(c.traffic.rx_bps) : '·'}
                        </td>
                        <td className={`${td} text-right font-mono text-xs text-upload`}>
                            {c.traffic.tx_bps ? rate(c.traffic.tx_bps) : '·'}
                        </td>
                        <td className={`${td} text-right font-mono text-xs text-soft`}>
                            {bytes(c.traffic.rx_bytes + c.traffic.tx_bytes)}
                        </td>
                        <td className={`${td} text-right font-mono text-[11px] text-muted`}>
                            {ago(c.first_seen_ms, now)}
                            {c.state && <div className="truncate">{c.state.toLowerCase()}</div>}
                        </td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
}

export function LogTable({
    entries,
    showDevice,
    onInspect,
}: {
    entries: LogEntry[];
    showDevice: boolean;
    onInspect?: (entry: LogEntry) => void;
}) {
    if (!entries.length) return <Empty>Connections appear here as they open and close.</Empty>;
    return (
        <table className="w-full table-fixed text-[13px]">
            <colgroup>
                <col className="w-[9%]" />
                <col className="w-[8%]" />
                {showDevice && <col className="w-[13%]" />}
                <col className="w-[14%]" />
                <col className="w-[30%]" />
                <col className="w-[14%]" />
                <col className="w-[12%]" />
            </colgroup>
            <thead>
                <tr>
                    <th className={th}>Time</th>
                    <th className={th}>Event</th>
                    {showDevice && <th className={th}>Device</th>}
                    <th className={th}>App</th>
                    <th className={th}>Remote</th>
                    <th className={th}>Protocol</th>
                    <th className={`${th} text-right`}>Bytes</th>
                </tr>
            </thead>
            <tbody className="divide-y divide-line/70">
                {entries.map((e) => (
                    <tr
                        key={`${e.device_id}-${e.connection.id}-${e.kind}`}
                        onClick={() => onInspect?.(e)}
                        title="Show connection details and captured data"
                        className={`cursor-pointer hover:bg-raised ${isExposedHttp(e.connection) ? 'bg-danger/[0.06]' : ''}`}
                    >
                        <td className={`${td} font-mono text-xs text-muted`}>{clock(e.ts_ms)}</td>
                        <td className={td}>
                            <Badge tone={e.kind === 'opened' ? 'pulse' : 'muted'}>
                                {e.kind === 'opened' ? 'open' : 'close'}
                            </Badge>
                        </td>
                        {showDevice && <td className={`${td} truncate text-soft`}>{e.device_name}</td>}
                        <td className={`${td} truncate text-soft`}>
                            {e.connection.app}
                            <span className="ml-1 font-mono text-[11px] text-muted">
                                {e.connection.direction === 'inbound' ? '↙' : '↗'}
                            </span>
                        </td>
                        <td className={td}>
                            <Remote c={e.connection} />
                        </td>
                        <td className={td}>
                            <Protocol c={e.connection} />
                        </td>
                        <td className={`${td} text-right font-mono text-xs text-soft`}>
                            {bytes(e.connection.traffic.rx_bytes + e.connection.traffic.tx_bytes)}
                        </td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
}

function Empty({ children }: { children: string }) {
    return <div className="flex h-full min-h-32 items-center justify-center text-sm text-muted">{children}</div>;
}
