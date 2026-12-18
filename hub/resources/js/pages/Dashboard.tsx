import { router } from '@inertiajs/react';
import { useEffect, useMemo, useRef, useState } from 'react';

import AddDevice, { type Downloads, type InstallCommands } from '../components/AddDevice';
import AppShell from '../components/AppShell';
import FlowCanvas, { type GraphNode } from '../components/FlowCanvas';
import FilterBar from '../components/FilterBar';
import Inspector from '../components/Inspector';
import { SystemPanel, type VitalsHistory, VitalsStrip } from '../components/SystemPanel';
import { ConnectionsTable, LogTable, MethodBadge } from '../components/Tables';
import { Badge, Button, Panel, RateBar } from '../components/ui';
import { emptyFilter, matchesConnection, matchesLog } from '../lib/filter';
import { ago, bytes, clock, endpoint, rate } from '../lib/format';
import { type Connection, type DeviceSummary, type Snapshot, isExposedHttp, useLive } from '../lib/live';
import { percent, vitalsLine, worstTone } from '../lib/vitals';

interface Props {
    agentKey: string;
    downloads: Downloads;
    install: InstallCommands;
}

const MAX_NODES = 24;
/** Two minutes of one-second samples for the CPU and memory sparklines. */
const HISTORY_POINTS = 120;

type Level = 'network' | 'device' | 'app';

interface Inspecting {
    deviceId: string;
    deviceName: string;
    connection: Connection;
}

export default function Dashboard({ agentKey, downloads, install }: Props) {
    const [deviceId, setDeviceId] = useState<string | null>(null);
    const [app, setApp] = useState<string | null>(null);
    const [selectedConnection, setSelectedConnection] = useState<number | null>(null);
    const [tab, setTab] = useState<'connections' | 'log'>('log');
    const [adding, setAdding] = useState(false);
    const [inspecting, setInspecting] = useState<Inspecting | null>(null);
    const [filter, setFilter] = useState(emptyFilter);
    const [consoleOpen, setConsoleOpen] = useStoredFlag('wirepulse-console', true);
    const [expanded, setExpanded] = useStoredFlag('wirepulse-expanded', false);
    const [systemOpen, setSystemOpen] = useStoredFlag('wirepulse-system', true);
    const vizRef = useRef<HTMLDivElement>(null);
    const { snapshot, status } = useLive(deviceId, app);

    const device = snapshot?.devices.find((d) => d.id === deviceId) ?? null;
    const vitals = useVitalsHistory(snapshot);
    const level: Level = app ? 'app' : deviceId ? 'device' : 'network';
    const now = snapshot?.ts_ms ?? Date.now();

    const openDevice = (id: string) => {
        setDeviceId(id);
        setApp(null);
        setSelectedConnection(null);
        setTab('connections');
    };
    const openApp = (name: string) => {
        setApp(name);
        setSelectedConnection(null);
        setTab('connections');
    };
    const goNetwork = () => {
        setDeviceId(null);
        setApp(null);
        setSelectedConnection(null);
        setTab('log');
    };

    const graph = useMemo(() => buildGraph(snapshot, level, device, app), [snapshot, level, device, app]);

    const connections = useMemo(() => {
        const all = snapshot?.device?.connections ?? [];
        return all.filter((c) => !app || c.app === app);
    }, [snapshot, app]);
    const shownConnections = useMemo(
        () => connections.filter((c) => matchesConnection(c, filter)),
        [connections, filter],
    );
    const allLog = snapshot?.log ?? [];
    const shownLog = useMemo(() => allLog.filter((e) => matchesLog(e, filter)), [allLog, filter]);
    const live = connections.find((c) => c.id === selectedConnection) ?? null;
    // Keep showing a picked connection after it closes, so its details stay readable...
    const [pinned, setPinned] = useState<Connection | null>(null);
    useEffect(() => {
        if (live) setPinned(live);
    }, [live]);
    const selected = live ?? (pinned && pinned.id === selectedConnection ? pinned : null);
    const selectedClosed = selected !== null && live === null;

    const select = (node: Pick<GraphNode, 'id' | 'kind'>) => {
        if (node.kind === 'device') openDevice(node.id);
        else if (node.kind === 'app') openApp(node.id);
        else if (node.kind === 'connection') {
            const id = Number(node.id.slice(1));
            setSelectedConnection((current) => (current === id ? null : id));
        }
    };

    const inspect = (connection: Connection, onDevice = deviceId, name = device?.name) => {
        if (onDevice) setInspecting({ deviceId: onDevice, deviceName: name ?? 'this device', connection });
    };

    const listMax = Math.max(1, ...graph.nodes.map((n) => Math.max(n.rx, n.tx)));
    const fullscreen = () => {
        if (document.fullscreenElement) void document.exitFullscreen();
        else void vizRef.current?.requestFullscreen?.();
    };

    return (
        <AppShell
            live={{ snapshot, status }}
            actions={
                <Button variant="primary" onClick={() => setAdding(true)}>
                    + Add device
                </Button>
            }
        >
            {(theme) => (
                <>
                    <nav className="flex items-center gap-2 px-5 pt-3 text-sm">
                        <Crumb active={level === 'network'} onClick={goNetwork}>
                            Network
                        </Crumb>
                        {deviceId && (
                            <>
                                <span className="text-muted">/</span>
                                <Crumb active={level === 'device'} onClick={() => deviceId && openDevice(deviceId)}>
                                    {device?.name ?? 'Device'}
                                </Crumb>
                            </>
                        )}
                        {app && (
                            <>
                                <span className="text-muted">/</span>
                                <Crumb active={!selected} onClick={() => setSelectedConnection(null)}>
                                    {app}
                                </Crumb>
                            </>
                        )}
                        {selected && (
                            <>
                                <span className="text-muted">/</span>
                                <Crumb active onClick={() => setSelectedConnection(null)}>
                                    {selected.remote_host ?? selected.remote_ip}:{selected.remote_port} ✕
                                </Crumb>
                            </>
                        )}
                        {device && <DeviceFacts device={device} now={now} />}
                    </nav>

                    <main
                        className={`grid min-h-0 flex-1 gap-3 px-5 py-3 ${expanded ? 'grid-cols-1' : 'grid-cols-[minmax(0,1fr)_340px]'}`}
                    >
                        <div
                            ref={vizRef}
                            className="relative min-h-0 overflow-hidden rounded-xl border border-line bg-panel/80 backdrop-blur"
                        >
                            {snapshot && graph.nodes.length === 0 && (
                                <EmptyGraph level={level} onAdd={() => setAdding(true)} />
                            )}
                            <FlowCanvas
                                key={`${level}:${deviceId}:${app}`}
                                center={graph.center}
                                nodes={graph.nodes}
                                rxTowardCenter={level === 'app'}
                                selected={selected ? `c${selected.id}` : null}
                                theme={theme}
                                onSelect={select}
                            />

                            {selected && deviceId && (
                                <ConnectionCard
                                    connection={selected}
                                    closed={selectedClosed}
                                    deviceName={device?.name ?? ''}
                                    onInspect={() => inspect(selected)}
                                    onClose={() => setSelectedConnection(null)}
                                />
                            )}

                            <div className="absolute top-3 right-3 flex gap-1.5">
                                <IconButton
                                    title={expanded ? 'Show side list and console' : 'Give the map the whole window'}
                                    onClick={() => setExpanded(!expanded)}
                                >
                                    {expanded ? '⤡' : '⤢'}
                                </IconButton>
                                <IconButton title="Full screen (Esc to leave)" onClick={fullscreen}>
                                    ⛶
                                </IconButton>
                            </div>
                            <Legend />
                        </div>

                        {!expanded && (
                            <Panel className="flex min-h-0 flex-col">
                                {level === 'device' && device && (
                                    <div
                                        className={`flex shrink-0 flex-col border-b border-line ${systemOpen ? 'max-h-[60%]' : ''}`}
                                    >
                                        <button
                                            onClick={() => setSystemOpen(!systemOpen)}
                                            className="flex items-center justify-between border-b border-line px-4 py-2.5 text-left hover:bg-raised"
                                        >
                                            <h3 className="font-mono text-[11px] tracking-widest text-muted uppercase">
                                                System
                                            </h3>
                                            <span className="font-mono text-[11px] text-muted">
                                                {systemOpen ? '▾ hide' : '▸ show'}
                                            </span>
                                        </button>
                                        {systemOpen && (
                                            <div className="min-h-0 overflow-x-hidden overflow-y-auto">
                                                <SystemPanel
                                                    device={device}
                                                    history={vitals.get(device.id)}
                                                    now={now}
                                                />
                                            </div>
                                        )}
                                    </div>
                                )}
                                <div className="flex items-center justify-between border-b border-line px-4 py-2.5">
                                    <h3 className="font-mono text-[11px] tracking-widest text-muted uppercase">
                                        {level === 'network'
                                            ? 'Devices'
                                            : level === 'device'
                                              ? 'Applications'
                                              : 'Connections'}
                                    </h3>
                                    <span className="font-mono text-[11px] text-muted">{graph.nodes.length}</span>
                                </div>
                                <ul className="min-h-0 flex-1 overflow-y-auto">
                                    {graph.nodes.map((node) => (
                                        <li key={node.id}>
                                            <button
                                                disabled={node.clickable === false}
                                                onClick={() => select(node)}
                                                className={`group flex w-full flex-col gap-1.5 border-b border-line/60 px-4 py-2.5 text-left transition hover:bg-raised disabled:cursor-default ${
                                                    selected && node.id === `c${selected.id}` ? 'bg-pulse/10' : ''
                                                }`}
                                            >
                                                <div className="flex items-center gap-2">
                                                    <span
                                                        className={`size-1.5 shrink-0 rounded-full ${
                                                            node.alert
                                                                ? 'bg-danger shadow-[0_0_6px_var(--color-danger)]'
                                                                : node.muted
                                                                  ? 'bg-muted'
                                                                  : 'bg-pulse shadow-[0_0_6px_var(--color-pulse)]'
                                                        }`}
                                                    />
                                                    <span
                                                        className={`min-w-0 flex-1 truncate text-sm ${node.muted ? 'text-muted' : 'text-text group-hover:text-pulse'}`}
                                                    >
                                                        {node.label}
                                                    </span>
                                                    {level === 'network' &&
                                                        snapshot?.devices.find((d) => d.id === node.id)?.is_hub && (
                                                            <Badge tone="pulse">hub</Badge>
                                                        )}
                                                    {node.alert && <Badge tone="danger">http</Badge>}
                                                </div>
                                                <div className="flex items-center justify-between font-mono text-[11px]">
                                                    <span className="text-pulse">↓ {rate(node.rx)}</span>
                                                    <span className="text-upload">↑ {rate(node.tx)}</span>
                                                </div>
                                                <RateBar rx={node.rx} tx={node.tx} max={listMax} />
                                                {level === 'network' &&
                                                    (() => {
                                                        const d = snapshot?.devices.find((x) => x.id === node.id);
                                                        return d?.online && d.system ? (
                                                            <VitalsStrip stats={d.system} />
                                                        ) : null;
                                                    })()}
                                                {node.sub && (
                                                    <div className="truncate font-mono text-[10.5px] text-muted">
                                                        {node.sub}
                                                    </div>
                                                )}
                                            </button>
                                        </li>
                                    ))}
                                </ul>
                                {level === 'device' && device && (
                                    <div className="border-t border-line p-3">
                                        <Button
                                            className="w-full justify-center"
                                            onClick={() => {
                                                if (
                                                    confirm(
                                                        `Forget ${device.name}? It returns if its agent reports again.`,
                                                    )
                                                ) {
                                                    router.delete(`/devices/${device.id}`, { onSuccess: goNetwork });
                                                }
                                            }}
                                        >
                                            Forget this device
                                        </Button>
                                    </div>
                                )}
                            </Panel>
                        )}
                    </main>

                    {!expanded && (
                        <section className={`mx-5 mb-4 flex flex-col ${consoleOpen ? 'h-[36vh] min-h-48' : ''}`}>
                            <Panel className="flex min-h-0 flex-1 flex-col">
                                <div className="flex items-center gap-1 border-b border-line px-2 py-1.5">
                                    <Tab
                                        active={consoleOpen && tab === 'connections'}
                                        onClick={() => {
                                            setTab('connections');
                                            setConsoleOpen(true);
                                        }}
                                        disabled={level === 'network'}
                                    >
                                        Connections{' '}
                                        {level !== 'network' && (
                                            <span className="ml-1 text-muted">{connections.length}</span>
                                        )}
                                    </Tab>
                                    <Tab
                                        active={consoleOpen && tab === 'log'}
                                        onClick={() => {
                                            setTab('log');
                                            setConsoleOpen(true);
                                        }}
                                    >
                                        Log
                                    </Tab>
                                    <span className="ml-auto pr-2 font-mono text-[11px] text-muted">
                                        {consoleOpen ? 'click a row for details and captured data' : ''}
                                    </span>
                                    <button
                                        onClick={() => setConsoleOpen(!consoleOpen)}
                                        className="rounded-md px-2 py-1 font-mono text-xs text-soft hover:text-pulse"
                                        title={consoleOpen ? 'Hide the console' : 'Show the console'}
                                    >
                                        {consoleOpen ? '▾ hide' : '▴ show'}
                                    </button>
                                </div>
                                {consoleOpen && (
                                    <FilterBar
                                        filter={filter}
                                        onChange={setFilter}
                                        showEvents={!(tab === 'connections' && level !== 'network')}
                                        shown={
                                            tab === 'connections' && level !== 'network'
                                                ? shownConnections.length
                                                : shownLog.length
                                        }
                                        total={
                                            tab === 'connections' && level !== 'network'
                                                ? connections.length
                                                : allLog.length
                                        }
                                    />
                                )}
                                {consoleOpen && (
                                    <div className="min-h-0 flex-1 overflow-auto">
                                        {tab === 'connections' && level !== 'network' ? (
                                            <ConnectionsTable
                                                connections={shownConnections}
                                                now={now}
                                                onApp={openApp}
                                                onInspect={(c) => inspect(c)}
                                                selected={selectedConnection}
                                            />
                                        ) : (
                                            <LogTable
                                                entries={shownLog}
                                                showDevice={level === 'network'}
                                                onInspect={(e) => inspect(e.connection, e.device_id, e.device_name)}
                                            />
                                        )}
                                    </div>
                                )}
                            </Panel>
                        </section>
                    )}

                    {adding && (
                        <AddDevice
                            agentKey={agentKey}
                            downloads={downloads}
                            install={install}
                            onClose={() => setAdding(false)}
                        />
                    )}
                    {inspecting && (
                        <Inspector
                            key={`${inspecting.deviceId}:${inspecting.connection.id}`}
                            deviceId={inspecting.deviceId}
                            deviceName={inspecting.deviceName}
                            connection={inspecting.connection}
                            onClose={() => setInspecting(null)}
                        />
                    )}
                </>
            )}
        </AppShell>
    );
}

function buildGraph(snapshot: Snapshot | null, level: Level, device: DeviceSummary | null, app: string | null) {
    const empty = {
        center: { id: 'center', label: 'Internet', kind: 'internet', rx: 0, tx: 0 } as GraphNode,
        nodes: [] as GraphNode[],
    };
    if (!snapshot) return empty;

    if (level === 'network') {
        const nodes: GraphNode[] = snapshot.devices.map((d) => ({
            id: d.id,
            label: d.name,
            sub: d.online
                ? `${d.is_hub ? 'hub · ' : ''}↓${rate(d.totals.rx_bps)} ↑${rate(d.totals.tx_bps)}`
                : `offline · ${ago(d.last_seen_ms, snapshot.ts_ms)} ago`,
            rx: d.online ? d.totals.rx_bps : 0,
            tx: d.online ? d.totals.tx_bps : 0,
            alert: d.online && d.exposed_http > 0,
            exposedRx: d.exposed_rx_bps,
            exposedTx: d.exposed_tx_bps,
            muted: !d.online,
            vitals: d.online && d.system ? vitalsLine(d.system) : undefined,
            vitalsTone: d.online && d.system ? worstTone(d.system) : undefined,
            kind: 'device',
        }));
        return {
            center: {
                id: 'internet',
                label: 'Internet',
                kind: 'internet',
                rx: snapshot.totals.rx_bps,
                tx: snapshot.totals.tx_bps,
                clickable: false,
            } as GraphNode,
            nodes,
        };
    }

    const detail = snapshot.device;
    const deviceNode: GraphNode = {
        id: device?.id ?? 'device',
        label: device?.name ?? 'Device',
        kind: 'device',
        rx: device?.totals.rx_bps ?? 0,
        tx: device?.totals.tx_bps ?? 0,
        muted: device ? !device.online : true,
    };
    if (!detail) return { center: deviceNode, nodes: [] };

    if (level === 'device') {
        const exposed = new Map<string, [number, number]>();
        for (const c of detail.connections.filter(isExposedHttp)) {
            const [rx, tx] = exposed.get(c.app) ?? [0, 0];
            exposed.set(c.app, [rx + c.traffic.rx_bps, tx + c.traffic.tx_bps]);
        }
        const apps = [...detail.apps].sort(
            (a, b) => b.traffic.rx_bps + b.traffic.tx_bps - (a.traffic.rx_bps + a.traffic.tx_bps),
        );
        const shown = apps.slice(0, MAX_NODES - 1);
        const rest = apps.slice(MAX_NODES - 1);
        const nodes: GraphNode[] = shown.map((a) => ({
            id: a.name,
            label: a.name,
            sub: `${a.connections} conn · ↓${rate(a.traffic.rx_bps)} ↑${rate(a.traffic.tx_bps)}`,
            rx: a.traffic.rx_bps,
            tx: a.traffic.tx_bps,
            exposedRx: exposed.get(a.name)?.[0] ?? 0,
            exposedTx: exposed.get(a.name)?.[1] ?? 0,
            alert: a.plaintext_http,
            muted: a.traffic.rx_bps + a.traffic.tx_bps === 0,
            kind: 'app',
        }));
        if (rest.length)
            nodes.push(
                others(
                    rest.map((a) => [a.traffic.rx_bps, a.traffic.tx_bps]),
                    `${rest.length} more apps`,
                ),
            );
        return { center: deviceNode, nodes };
    }

    const conns = detail.connections
        .filter((c) => c.app === app)
        .sort(
            (a, b) =>
                b.traffic.rx_bps + b.traffic.tx_bps - (a.traffic.rx_bps + a.traffic.tx_bps) ||
                b.traffic.rx_bytes + b.traffic.tx_bytes - (a.traffic.rx_bytes + a.traffic.tx_bytes),
        );
    const shown = conns.slice(0, MAX_NODES - 1);
    const rest = conns.slice(MAX_NODES - 1);
    const nodes: GraphNode[] = shown.map((c) => {
        const exposed = isExposedHttp(c);
        return {
            id: `c${c.id}`,
            label: `${c.remote_host ?? c.remote_ip}:${c.remote_port}`,
            sub: c.http_method
                ? `${c.http_method} ${c.http_path ?? ''}`
                : `${c.app_protocol ?? c.transport} · ${c.direction === 'inbound' ? 'in' : 'out'} · ${bytes(c.traffic.rx_bytes + c.traffic.tx_bytes)}`,
            rx: c.traffic.rx_bps,
            tx: c.traffic.tx_bps,
            exposedRx: exposed ? c.traffic.rx_bps : 0,
            exposedTx: exposed ? c.traffic.tx_bps : 0,
            alert: exposed,
            local: c.remote_is_local,
            kind: 'connection',
        };
    });
    if (rest.length)
        nodes.push(
            others(
                rest.map((c) => [c.traffic.rx_bps, c.traffic.tx_bps]),
                `${rest.length} more connections`,
            ),
        );
    const appStat = detail.apps.find((a) => a.name === app);
    return {
        center: {
            id: app ?? 'app',
            label: app ?? 'App',
            kind: 'app',
            rx: appStat?.traffic.rx_bps ?? 0,
            tx: appStat?.traffic.tx_bps ?? 0,
            alert: appStat?.plaintext_http,
        } as GraphNode,
        nodes,
    };
}

function others(rates: [number, number][], label: string): GraphNode {
    return {
        id: '__others',
        label,
        kind: 'other',
        rx: rates.reduce((s, [rx]) => s + rx, 0),
        tx: rates.reduce((s, [, tx]) => s + tx, 0),
        clickable: false,
    };
}

/** Details of the connection picked on the map, pinned to the map's left edge. */
function ConnectionCard({
    connection: c,
    closed,
    deviceName,
    onInspect,
    onClose,
}: {
    connection: Connection;
    closed: boolean;
    deviceName: string;
    onInspect: () => void;
    onClose: () => void;
}) {
    const exposed = isExposedHttp(c);
    const rows: [string, React.ReactNode][] = [
        ['Remote host', c.remote_host ?? '—'],
        ['Remote', endpoint(c.remote_ip, c.remote_port)],
        ['Local', `${deviceName} · ${endpoint(c.local_ip, c.local_port)}`],
        ['App', `${c.app}${c.pid ? ` (pid ${c.pid})` : ''}`],
        ['Direction', c.direction === 'outbound' ? 'outbound: this device connected' : 'inbound: the remote connected'],
        ['Protocol', `${c.transport.toUpperCase()}${c.app_protocol ? ` · ${c.app_protocol}` : ''}`],
        ...(c.http_method
            ? ([['Request', `${c.http_method} ${c.http_path ?? ''}`]] as [string, React.ReactNode][])
            : []),
        ['State', c.state?.toLowerCase() ?? '—'],
        ['Network', c.remote_is_local ? 'local / tailnet' : 'internet'],
        ['Opened', clock(c.first_seen_ms)],
        ['Received', bytes(c.traffic.rx_bytes)],
        ['Sent', bytes(c.traffic.tx_bytes)],
    ];
    return (
        <div className="absolute top-3 bottom-14 left-3 z-10 flex w-80 flex-col overflow-hidden rounded-xl border border-pulse/30 bg-panel/95 shadow-xl backdrop-blur">
            <div className="flex items-center gap-2 border-b border-line px-4 py-2.5">
                <span className="text-sm font-semibold">Connection</span>
                {c.http_method && <MethodBadge method={c.http_method} />}
                {exposed && <Badge tone="danger">plain http</Badge>}
                {closed && <Badge>closed</Badge>}
                <button onClick={onClose} className="ml-auto text-muted hover:text-text" aria-label="Close">
                    ✕
                </button>
            </div>
            <div className="grid grid-cols-2 gap-2 border-b border-line px-4 py-3 font-mono">
                <div>
                    <div className="text-[10px] tracking-widest text-muted uppercase">Down</div>
                    <div className="text-lg text-pulse">{rate(closed ? 0 : c.traffic.rx_bps)}</div>
                </div>
                <div>
                    <div className="text-[10px] tracking-widest text-muted uppercase">Up</div>
                    <div className="text-lg text-upload">{rate(closed ? 0 : c.traffic.tx_bps)}</div>
                </div>
            </div>
            <dl className="min-h-0 flex-1 overflow-y-auto px-4 py-3 text-[12.5px]">
                {rows.map(([label, value]) => (
                    <div key={label} className="grid grid-cols-[88px_1fr] gap-2 py-1">
                        <dt className="text-muted">{label}</dt>
                        <dd className="font-mono break-all text-text">{value}</dd>
                    </div>
                ))}
            </dl>
            <div className="border-t border-line p-3">
                <Button variant="primary" className="w-full justify-center" onClick={onInspect}>
                    Inspect captured data
                </Button>
            </div>
        </div>
    );
}

function useStoredFlag(key: string, initial: boolean): [boolean, (value: boolean) => void] {
    const [value, setValue] = useState(() => {
        try {
            const saved = window.localStorage.getItem(key);
            return saved === null ? initial : saved === '1';
        } catch {
            return initial;
        }
    });
    useEffect(() => {
        try {
            window.localStorage.setItem(key, value ? '1' : '0');
        } catch {
            // Not saved: the layout resets on the next visit...
        }
    }, [key, value]);
    return [value, setValue];
}

function IconButton({ children, title, onClick }: { children: React.ReactNode; title: string; onClick: () => void }) {
    return (
        <button
            onClick={onClick}
            title={title}
            aria-label={title}
            className="flex size-8 items-center justify-center rounded-lg border border-line bg-ink/70 text-soft backdrop-blur transition hover:border-pulse/50 hover:text-pulse"
        >
            {children}
        </button>
    );
}

function Crumb({ children, active, onClick }: { children: React.ReactNode; active?: boolean; onClick?: () => void }) {
    return (
        <button
            onClick={onClick}
            className={`rounded-md px-2 py-0.5 transition ${active ? 'bg-pulse/10 text-pulse' : 'text-soft hover:text-text'}`}
        >
            {children}
        </button>
    );
}

function Tab({
    children,
    active,
    onClick,
    disabled,
}: {
    children: React.ReactNode;
    active: boolean;
    onClick: () => void;
    disabled?: boolean;
}) {
    return (
        <button
            onClick={onClick}
            disabled={disabled}
            className={`rounded-md px-3 py-1 text-sm transition disabled:opacity-40 ${active ? 'bg-pulse/10 text-pulse' : 'text-soft hover:text-text'}`}
        >
            {children}
        </button>
    );
}

function DeviceFacts({ device, now }: { device: DeviceSummary; now: number }) {
    return (
        <div className="ml-auto flex items-center gap-2 font-mono text-[11px] text-muted">
            <span>
                {device.os} {device.os_version}
            </span>
            <span>·</span>
            <span>{device.addresses.slice(0, 2).join(', ')}</span>
            <span>·</span>
            <span>agent {device.agent_version}</span>
            {device.is_hub && <Badge tone="pulse">hub</Badge>}
            {device.mode === 'sockets' && <Badge tone="warn">no capture: sockets only</Badge>}
            {!device.online && <Badge tone="danger">offline {ago(device.last_seen_ms, now)}</Badge>}
        </div>
    );
}

function Legend() {
    return (
        <div className="pointer-events-none absolute right-3 bottom-3 flex items-center gap-4 rounded-lg border border-line bg-ink/70 px-3 py-1.5 font-mono text-[10.5px] text-muted backdrop-blur">
            <span className="flex items-center gap-1.5">
                <span className="h-0.5 w-4 rounded bg-pulse shadow-[0_0_6px_var(--color-pulse)]" /> download
            </span>
            <span className="flex items-center gap-1.5">
                <span className="h-0.5 w-4 rounded bg-upload shadow-[0_0_6px_var(--color-upload)]" /> upload
            </span>
            <span className="flex items-center gap-1.5">
                <span className="h-0.5 w-4 rounded bg-danger shadow-[0_0_6px_var(--color-danger)]" /> plain HTTP to
                internet
            </span>
            <span>line width = speed</span>
        </div>
    );
}

function EmptyGraph({ level, onAdd }: { level: string; onAdd: () => void }) {
    return (
        <div className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 text-center">
            {level === 'network' ? (
                <>
                    <p className="text-soft">No agents have reported yet.</p>
                    <Button variant="primary" onClick={onAdd}>
                        + Add your first device
                    </Button>
                </>
            ) : (
                <p className="text-soft">Waiting for traffic…</p>
            )}
        </div>
    );
}

/** CPU and memory use per device over the last two minutes, gathered from the live snapshots. */
function useVitalsHistory(snapshot: Snapshot | null): Map<string, VitalsHistory> {
    const [history, setHistory] = useState(() => new Map<string, VitalsHistory>());
    useEffect(() => {
        if (!snapshot) return;
        setHistory((previous) => {
            const next = new Map<string, VitalsHistory>();
            for (const d of snapshot.devices) {
                const before = previous.get(d.id);
                if (!d.online || !d.system) {
                    if (before) next.set(d.id, before);
                    continue;
                }
                const keep = (points: number[] | undefined, value: number) =>
                    [...(points ?? []), value].slice(-HISTORY_POINTS);
                next.set(d.id, {
                    cpu: keep(before?.cpu, d.system.cpu_usage),
                    memory: keep(before?.memory, percent(d.system.memory_used, d.system.memory_total)),
                });
            }
            return next;
        });
    }, [snapshot]);
    return history;
}
