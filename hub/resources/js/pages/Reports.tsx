import { useEffect, useMemo, useState } from 'react';

import AppShell from '../components/AppShell';
import { Badge, Panel } from '../components/ui';
import { bytes } from '../lib/format';

interface Props {
    historyHours: number;
}

interface AppBytes {
    device_id: string;
    app: string;
    rx: number;
    tx: number;
    exposed: number;
}

interface DeviceReport {
    id: string;
    name: string;
    rx: number;
    tx: number;
    exposed: number;
    connections: number;
    insecure_connections: number;
    apps: AppBytes[];
}

interface Destination {
    destination: string;
    local: number;
    connections: number;
    devices: number;
    rx: number;
    tx: number;
    insecure: number;
    apps: string | null;
    methods: string | null;
    device_names: string | null;
}

interface Point {
    t: number;
    device_id: string;
    rx: number;
    tx: number;
}

interface Report {
    hours: number;
    since_ms: number;
    now_ms: number;
    bucket_ms: number;
    totals: {
        rx: number;
        tx: number;
        exposed: number;
        connections: number;
        insecure_connections: number;
        devices: number;
    };
    devices: DeviceReport[];
    names: Record<string, string>;
    destinations: Destination[];
    insecure_destinations: Destination[];
    timeline: Point[];
    hourly: Point[];
    top_apps: { app: string; rx: number; tx: number; devices: number }[];
    protocols: { protocol: string; connections: number; bytes: number }[];
}

/** One colour per device, the same on every chart. */
const SERIES = [
    'var(--color-pulse)',
    'var(--color-upload)',
    '#4ea8ff',
    '#c084fc',
    '#f472b6',
    '#facc15',
    '#2dd4bf',
    '#a3e635',
    '#fb7185',
    '#94a3b8',
];

export default function Reports({ historyHours }: Props) {
    const periods = [1, 6, 12, 24, 48, 72, 168].filter((h) => h <= historyHours);
    const [hours, setHours] = useState(Math.min(24, historyHours));
    const [report, setReport] = useState<Report | null>(null);

    useEffect(() => {
        let active = true;
        const load = () =>
            fetch(`/reports/data?hours=${hours}`, {
                headers: { Accept: 'application/json' },
                credentials: 'same-origin',
            })
                .then((r) => r.json())
                .then((json: Report) => active && setReport(json));
        void load();
        const timer = window.setInterval(load, 60_000);
        return () => {
            active = false;
            window.clearInterval(timer);
        };
    }, [hours]);

    const colors = useMemo(() => {
        const map = new Map<string, string>();
        report?.devices.forEach((d, i) => map.set(d.id, SERIES[i % SERIES.length]));
        return map;
    }, [report]);

    return (
        <AppShell>
            {() => (
                <main className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
                    <div className="mb-4 flex flex-wrap items-center gap-3">
                        <h1 className="text-lg font-semibold">Reports</h1>
                        <div className="inline-flex rounded-lg border border-line p-0.5">
                            {periods.map((h) => (
                                <button
                                    key={h}
                                    onClick={() => setHours(h)}
                                    className={`rounded-md px-3 py-1 text-sm ${hours === h ? 'bg-pulse/15 text-pulse' : 'text-soft hover:text-text'}`}
                                >
                                    {h < 24 ? `${h} h` : `${h / 24} d`}
                                </button>
                            ))}
                        </div>
                        <span className="text-xs text-muted">
                            From stored history (kept {historyHours} h). Refreshes every minute.
                        </span>
                    </div>

                    {!report && <p className="py-24 text-center text-muted">Building the report…</p>}

                    {report && (
                        <div className="grid gap-4">
                            <div className="grid grid-cols-2 gap-3 lg:grid-cols-5">
                                <Card label="Downloaded" value={bytes(report.totals.rx)} tone="text-pulse" />
                                <Card label="Uploaded" value={bytes(report.totals.tx)} tone="text-upload" />
                                <Card label="Connections" value={report.totals.connections.toLocaleString()} />
                                <Card label="Active devices" value={String(report.totals.devices)} />
                                <Card
                                    label="Plain HTTP to internet"
                                    value={bytes(report.totals.exposed)}
                                    detail={`${report.totals.insecure_connections.toLocaleString()} connections`}
                                    tone={report.totals.exposed ? 'text-danger' : 'text-text'}
                                />
                            </div>

                            <Section title="Traffic over time" hint="When devices are busy: stacked by device.">
                                <Timeline report={report} colors={colors} />
                            </Section>

                            <div className="grid gap-4 xl:grid-cols-2">
                                <Section title="Data by device and application" hint="Click a device to see its apps.">
                                    <Breakdown report={report} colors={colors} />
                                </Section>
                                <Section
                                    title="Activity by hour of day"
                                    hint="Your local time. Darker means more data."
                                >
                                    <Heatmap report={report} />
                                </Section>
                            </div>

                            <div className="grid gap-4 xl:grid-cols-2">
                                <Section title="Devices by connections" hint="Where most connections come from.">
                                    <Ranked
                                        rows={[...report.devices].sort((a, b) => b.connections - a.connections)}
                                        value={(d) => d.connections}
                                        format={(v) => `${v.toLocaleString()} conn`}
                                        color={(d) => colors.get(d.id)}
                                    />
                                </Section>
                                <Section title="Devices by data used">
                                    <Ranked
                                        rows={report.devices}
                                        value={(d) => d.rx + d.tx}
                                        format={bytes}
                                        color={(d) => colors.get(d.id)}
                                    />
                                </Section>
                            </div>

                            <Section
                                title="Most popular destinations"
                                hint="By data, from connections that have closed."
                            >
                                <Destinations rows={report.destinations} />
                            </Section>

                            <div className="grid gap-4 xl:grid-cols-2">
                                <Section title="Top applications" hint="Across all devices.">
                                    <Ranked
                                        rows={report.top_apps.map((a) => ({ ...a, name: a.app }))}
                                        value={(a) => a.rx + a.tx}
                                        format={(v) => bytes(v)}
                                        sub={(a) => `${a.devices} device${a.devices === 1 ? '' : 's'}`}
                                    />
                                </Section>
                                <Section title="Protocols" hint="Share of closed connections.">
                                    <Protocols rows={report.protocols} />
                                </Section>
                            </div>

                            <div className="grid gap-4 xl:grid-cols-2">
                                <Section
                                    title="Devices sending insecure traffic"
                                    hint="Plain HTTP to hosts on the internet."
                                >
                                    <Ranked
                                        rows={[...report.devices]
                                            .filter((d) => d.exposed > 0 || d.insecure_connections > 0)
                                            .sort((a, b) => b.exposed - a.exposed)}
                                        value={(d) => d.exposed}
                                        format={bytes}
                                        sub={(d) => `${d.insecure_connections} plain HTTP connections`}
                                        tone="bg-danger"
                                        empty="No plain HTTP to the internet in this period."
                                    />
                                </Section>
                                <Section title="Insecure destinations" hint="Hosts reached over plain HTTP.">
                                    <Destinations rows={report.insecure_destinations} insecure />
                                </Section>
                            </div>
                        </div>
                    )}
                </main>
            )}
        </AppShell>
    );
}

function Card({
    label,
    value,
    detail,
    tone = 'text-text',
}: {
    label: string;
    value: string;
    detail?: string;
    tone?: string;
}) {
    return (
        <Panel className="px-4 py-3">
            <div className="font-mono text-[10.5px] tracking-widest text-muted uppercase">{label}</div>
            <div className={`mt-1 font-mono text-2xl tabular-nums ${tone}`}>{value}</div>
            {detail && <div className="font-mono text-xs text-muted">{detail}</div>}
        </Panel>
    );
}

function Section({ title, hint, children }: { title: string; hint?: string; children: React.ReactNode }) {
    return (
        <Panel className="overflow-hidden">
            <div className="flex items-baseline gap-2 border-b border-line px-4 py-2.5">
                <h2 className="text-sm font-semibold">{title}</h2>
                {hint && <span className="text-xs text-muted">{hint}</span>}
            </div>
            <div className="p-4">{children}</div>
        </Panel>
    );
}

function Timeline({ report, colors }: { report: Report; colors: Map<string, string> }) {
    const [mode, setMode] = useState<'total' | 'rx' | 'tx'>('total');
    const [hover, setHover] = useState<number | null>(null);

    const { times, series, max } = useMemo(() => {
        const start = Math.floor(report.since_ms / report.bucket_ms) * report.bucket_ms;
        const times: number[] = [];
        for (let t = start; t <= report.now_ms; t += report.bucket_ms) times.push(t);
        const index = new Map(times.map((t, i) => [t, i]));
        const ids = report.devices.map((d) => d.id);
        const series = ids.map((id) => ({ id, values: Array.from({ length: times.length }, () => 0) }));
        const byId = new Map(series.map((s) => [s.id, s]));
        for (const p of report.timeline) {
            const i = index.get(p.t);
            const s = byId.get(p.device_id);
            if (i === undefined || !s) continue;
            s.values[i] += mode === 'rx' ? p.rx : mode === 'tx' ? p.tx : p.rx + p.tx;
        }
        let max = 1;
        for (let i = 0; i < times.length; i++)
            max = Math.max(
                max,
                series.reduce((sum, s) => sum + s.values[i], 0),
            );
        return { times, series, max };
    }, [report, mode]);

    const W = 1000;
    const H = 240;
    const x = (i: number) => (times.length <= 1 ? 0 : (i / (times.length - 1)) * W);
    const y = (v: number) => H - (v / max) * (H - 10);
    const stacked: { id: string; path: string }[] = [];
    const base = Array.from({ length: times.length }, () => 0);
    for (const s of series) {
        const top = s.values.map((v, i) => base[i] + v);
        const upper = top.map((v, i) => `${x(i)},${y(v)}`).join(' L ');
        const lower = base
            .map((v, i) => `${x(i)},${y(v)}`)
            .reverse()
            .join(' L ');
        stacked.push({ id: s.id, path: `M ${upper} L ${lower} Z` });
        top.forEach((v, i) => (base[i] = v));
    }
    const perSecond = (v: number) => `${bytes(v)} (${bytes(v / (report.bucket_ms / 1000))}/s avg)`;

    return (
        <div>
            <div className="mb-2 flex items-center gap-2 text-xs">
                {(['total', 'rx', 'tx'] as const).map((m) => (
                    <button
                        key={m}
                        onClick={() => setMode(m)}
                        className={`rounded-md px-2 py-0.5 ${mode === m ? 'bg-pulse/15 text-pulse' : 'text-soft hover:text-text'}`}
                    >
                        {m === 'total' ? 'Down + up' : m === 'rx' ? 'Download' : 'Upload'}
                    </button>
                ))}
                <span className="ml-auto font-mono text-muted">
                    peak {bytes(max)} per {Math.round(report.bucket_ms / 60000)} min
                </span>
            </div>
            <div
                className="relative"
                onMouseLeave={() => setHover(null)}
                onMouseMove={(e) => {
                    const box = e.currentTarget.getBoundingClientRect();
                    setHover(Math.round(((e.clientX - box.left) / box.width) * (times.length - 1)));
                }}
            >
                <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" className="h-60 w-full">
                    {[0.25, 0.5, 0.75].map((f) => (
                        <line
                            key={f}
                            x1={0}
                            x2={W}
                            y1={H * f}
                            y2={H * f}
                            stroke="var(--color-line)"
                            strokeDasharray="4 6"
                        />
                    ))}
                    {stacked.map((s) => (
                        <path
                            key={s.id}
                            d={s.path}
                            fill={colors.get(s.id)}
                            fillOpacity={0.55}
                            stroke={colors.get(s.id)}
                            strokeWidth={1}
                            vectorEffect="non-scaling-stroke"
                        />
                    ))}
                    {hover !== null && (
                        <line
                            x1={x(hover)}
                            x2={x(hover)}
                            y1={0}
                            y2={H}
                            stroke="var(--color-text)"
                            strokeOpacity={0.4}
                            vectorEffect="non-scaling-stroke"
                        />
                    )}
                </svg>
                {hover !== null && times[hover] !== undefined && (
                    <div
                        className="pointer-events-none absolute top-2 z-10 w-64 rounded-lg border border-line bg-panel/95 p-3 text-xs shadow-xl"
                        style={{
                            left: `min(calc(${(hover / Math.max(1, times.length - 1)) * 100}% + 12px), calc(100% - 16rem))`,
                        }}
                    >
                        <div className="mb-1 font-mono text-muted">
                            {new Date(times[hover]).toLocaleString([], {
                                hour12: false,
                                weekday: 'short',
                                hour: '2-digit',
                                minute: '2-digit',
                            })}
                        </div>
                        {series
                            .filter((s) => s.values[hover] > 0)
                            .sort((a, b) => b.values[hover] - a.values[hover])
                            .map((s) => (
                                <div key={s.id} className="flex items-center gap-2">
                                    <span className="size-2 rounded-full" style={{ background: colors.get(s.id) }} />
                                    <span className="flex-1 truncate">{report.names[s.id] ?? s.id}</span>
                                    <span className="font-mono">{perSecond(s.values[hover])}</span>
                                </div>
                            ))}
                    </div>
                )}
                <div className="mt-1 flex justify-between font-mono text-[10.5px] text-muted">
                    {[0, 0.25, 0.5, 0.75, 1].map((f) => {
                        const t = times[Math.round(f * (times.length - 1))];
                        return (
                            <span key={f}>
                                {t
                                    ? new Date(t).toLocaleTimeString([], {
                                          hour12: false,
                                          hour: '2-digit',
                                          minute: '2-digit',
                                      })
                                    : ''}
                            </span>
                        );
                    })}
                </div>
            </div>
            <Legend devices={report.devices} colors={colors} />
        </div>
    );
}

function Legend({ devices, colors }: { devices: DeviceReport[]; colors: Map<string, string> }) {
    return (
        <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-xs text-soft">
            {devices.map((d) => (
                <span key={d.id} className="flex items-center gap-1.5">
                    <span className="size-2 rounded-full" style={{ background: colors.get(d.id) }} />
                    {d.name}
                </span>
            ))}
        </div>
    );
}

function Breakdown({ report, colors }: { report: Report; colors: Map<string, string> }) {
    const [open, setOpen] = useState<string | null>(report.devices[0]?.id ?? null);
    const max = Math.max(1, ...report.devices.map((d) => d.rx + d.tx));
    if (!report.devices.length) return <Empty>No traffic recorded in this period.</Empty>;

    return (
        <div className="grid gap-1">
            {report.devices.map((d) => {
                const appMax = Math.max(1, ...d.apps.map((a) => a.rx + a.tx));
                return (
                    <div key={d.id} className="rounded-lg border border-line/70">
                        <button
                            onClick={() => setOpen(open === d.id ? null : d.id)}
                            className="flex w-full items-center gap-3 px-3 py-2 text-left hover:bg-raised"
                        >
                            <span className="size-2 rounded-full" style={{ background: colors.get(d.id) }} />
                            <span className="w-36 truncate text-sm">{d.name}</span>
                            <Bar value={d.rx + d.tx} max={max} rx={d.rx} />
                            <span className="w-24 text-right font-mono text-xs">{bytes(d.rx + d.tx)}</span>
                            <span className="text-xs text-muted">{open === d.id ? '▾' : '▸'}</span>
                        </button>
                        {open === d.id && (
                            <div className="grid gap-1 border-t border-line/70 px-3 py-2">
                                {d.apps.map((a) => (
                                    <div key={a.app} className="flex items-center gap-3 text-xs">
                                        <span className="w-36 truncate pl-5 text-soft">{a.app}</span>
                                        <Bar value={a.rx + a.tx} max={appMax} rx={a.rx} />
                                        <span className="w-44 text-right font-mono text-muted">
                                            ↓{bytes(a.rx)} ↑{bytes(a.tx)}
                                        </span>
                                        {a.exposed > 0 && <Badge tone="danger">http {bytes(a.exposed)}</Badge>}
                                    </div>
                                ))}
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
}

function Bar({ value, max, rx }: { value: number; max: number; rx: number }) {
    const width = (value / max) * 100;
    const down = value ? (rx / value) * 100 : 0;
    return (
        <div className="h-2 flex-1 overflow-hidden rounded-full bg-line">
            <div className="flex h-full" style={{ width: `${width}%` }}>
                <div className="h-full bg-pulse" style={{ width: `${down}%` }} />
                <div className="h-full flex-1 bg-upload" />
            </div>
        </div>
    );
}

function Heatmap({ report }: { report: Report }) {
    const rows = report.devices.map((d) => {
        const hours = Array.from({ length: 24 }, () => 0);
        for (const p of report.hourly) if (p.device_id === d.id) hours[new Date(p.t).getHours()] += p.rx + p.tx;
        return { device: d, hours };
    });
    const max = Math.max(1, ...rows.flatMap((r) => r.hours));
    if (!rows.length) return <Empty>No traffic recorded in this period.</Empty>;

    return (
        <div className="overflow-x-auto">
            <table className="w-full border-separate border-spacing-0.5 text-xs">
                <thead>
                    <tr>
                        <th />
                        {Array.from({ length: 24 }, (_, h) => (
                            <th key={h} className="font-mono text-[10px] font-normal text-muted">
                                {h % 3 === 0 ? String(h).padStart(2, '0') : ''}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {rows.map(({ device, hours }) => (
                        <tr key={device.id}>
                            <td className="max-w-32 truncate pr-2 text-soft">{device.name}</td>
                            {hours.map((v, h) => (
                                <td
                                    key={h}
                                    title={`${device.name}, ${String(h).padStart(2, '0')}:00 to ${String(h).padStart(2, '0')}:59: ${bytes(v)}`}
                                    className="h-6 min-w-4 rounded-sm"
                                    style={{
                                        background: v ? 'var(--color-pulse)' : 'var(--color-line)',
                                        opacity: v ? 0.15 + 0.85 * Math.sqrt(v / max) : 0.5,
                                    }}
                                />
                            ))}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}

function Ranked<T extends { name: string }>({
    rows,
    value,
    format,
    color,
    sub,
    tone = 'bg-pulse',
    empty = 'Nothing recorded in this period.',
}: {
    rows: T[];
    value: (row: T) => number;
    format: (v: number) => string;
    color?: (row: T) => string | undefined;
    sub?: (row: T) => string;
    tone?: string;
    empty?: string;
}) {
    const top = rows.slice(0, 12);
    const max = Math.max(1, ...top.map(value));
    if (!top.length) return <Empty>{empty}</Empty>;

    return (
        <ol className="grid gap-2">
            {top.map((row, i) => (
                <li key={`${row.name}-${i}`} className="flex items-center gap-3 text-sm">
                    <span className="w-5 text-right font-mono text-xs text-muted">{i + 1}</span>
                    {color && <span className="size-2 rounded-full" style={{ background: color(row) }} />}
                    <div className="w-40 min-w-0">
                        <div className="truncate">{row.name}</div>
                        {sub && <div className="truncate text-xs text-muted">{sub(row)}</div>}
                    </div>
                    <div className="h-2 flex-1 overflow-hidden rounded-full bg-line">
                        <div
                            className={`h-full rounded-full ${tone}`}
                            style={{ width: `${(value(row) / max) * 100}%` }}
                        />
                    </div>
                    <span className="w-28 text-right font-mono text-xs">{format(value(row))}</span>
                </li>
            ))}
        </ol>
    );
}

function Destinations({ rows, insecure }: { rows: Destination[]; insecure?: boolean }) {
    if (!rows.length)
        return (
            <Empty>
                {insecure ? 'No plain HTTP to the internet in this period.' : 'No closed connections in this period.'}
            </Empty>
        );
    const max = Math.max(1, ...rows.map((r) => r.rx + r.tx));

    return (
        <div className="overflow-x-auto">
            <table className="w-full text-sm">
                <thead>
                    <tr className="text-left font-mono text-[10.5px] tracking-wider text-muted uppercase">
                        <th className="py-1.5 pr-3 font-medium">Destination</th>
                        <th className="py-1.5 pr-3 font-medium">Used by</th>
                        <th className="py-1.5 pr-3 text-right font-medium">Conn</th>
                        <th className="w-1/4 py-1.5 pr-3 font-medium">Data</th>
                    </tr>
                </thead>
                <tbody className="divide-y divide-line/60">
                    {rows.map((r) => (
                        <tr key={r.destination}>
                            <td className="max-w-64 py-1.5 pr-3">
                                <div className={`truncate ${r.insecure ? 'text-danger' : ''}`}>{r.destination}</div>
                                <div className="flex gap-1">
                                    {r.local ? <Badge>local</Badge> : null}
                                    {r.insecure > 0 && <Badge tone="danger">http ×{r.insecure}</Badge>}
                                    {r.methods?.split(',').map((m) => (
                                        <Badge key={m} tone={m === 'POST' ? 'cyan' : 'muted'}>
                                            {m}
                                        </Badge>
                                    ))}
                                </div>
                            </td>
                            <td className="max-w-56 py-1.5 pr-3">
                                <div className="truncate text-xs text-soft">
                                    {r.device_names?.split(',').join(', ')}
                                </div>
                                <div className="truncate text-xs text-muted">{r.apps?.split(',').join(', ')}</div>
                            </td>
                            <td className="py-1.5 pr-3 text-right font-mono text-xs">
                                {r.connections.toLocaleString()}
                            </td>
                            <td className="py-1.5 pr-3">
                                <div className="flex items-center gap-2">
                                    <Bar value={r.rx + r.tx} max={max} rx={r.rx} />
                                    <span className="w-20 text-right font-mono text-xs">{bytes(r.rx + r.tx)}</span>
                                </div>
                            </td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}

function Protocols({ rows }: { rows: Report['protocols'] }) {
    const total = rows.reduce((s, r) => s + r.connections, 0);
    if (!total) return <Empty>No closed connections in this period.</Empty>;
    const tones: Record<string, string> = {
        tls: 'bg-pulse',
        quic: 'bg-pulse-dim',
        http: 'bg-danger',
        dns: 'bg-upload',
    };

    return (
        <div>
            <div className="mb-3 flex h-3 overflow-hidden rounded-full">
                {rows.map((r) => (
                    <div
                        key={r.protocol}
                        className={tones[r.protocol] ?? 'bg-muted'}
                        style={{ width: `${(r.connections / total) * 100}%` }}
                        title={r.protocol}
                    />
                ))}
            </div>
            <div className="grid grid-cols-2 gap-2 text-sm">
                {rows.map((r) => (
                    <div key={r.protocol} className="flex items-center gap-2">
                        <span className={`size-2 rounded-full ${tones[r.protocol] ?? 'bg-muted'}`} />
                        <span className="flex-1 uppercase">{r.protocol}</span>
                        <span className="font-mono text-xs text-muted">
                            {Math.round((r.connections / total) * 100)}% · {bytes(r.bytes)}
                        </span>
                    </div>
                ))}
            </div>
        </div>
    );
}

function Empty({ children }: { children: string }) {
    return <p className="py-6 text-center text-sm text-muted">{children}</p>;
}
