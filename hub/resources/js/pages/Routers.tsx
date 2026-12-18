import { router as inertia } from '@inertiajs/react';
import { type ReactNode, useMemo, useState } from 'react';

import AppShell from '../components/AppShell';
import RouterForm from '../components/RouterForm';
import { Meter, Sparkline } from '../components/SystemPanel';
import { Badge, Button, Panel } from '../components/ui';
import { ago, bytes, rate } from '../lib/format';
import { KIND_LABEL, type Reading, type RouterClient, type RouterEntry, useGateway, useRouters } from '../lib/routers';
import { duration, percent, usageTone } from '../lib/vitals';

/** Routers the hub reads over the network: health, internet link, interfaces, Wi-Fi and clients. */
export default function Routers() {
    const { data, failed, refresh } = useRouters();
    const gateway = useGateway();
    const [selected, setSelected] = useState<number | null>(null);
    const [form, setForm] = useState<'add' | 'edit' | null>(null);

    const routers = data?.routers ?? [];
    const entry = routers.find((r) => r.router.id === selected) ?? routers[0] ?? null;

    const remove = (target: RouterEntry) => {
        inertia.delete(`/routers/${target.router.id}`, { onSuccess: refresh });
    };

    return (
        <AppShell
            actions={
                <Button variant="primary" onClick={() => setForm('add')}>
                    + Add router
                </Button>
            }
        >
            {() => (
                <main className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
                    {failed && <p className="mb-3 text-sm text-danger">The hub isn't answering. Trying again…</p>}

                    {routers.length > 1 && (
                        <div className="mb-3 flex flex-wrap gap-2">
                            {routers.map((r) => (
                                <Button
                                    key={r.router.id}
                                    onClick={() => setSelected(r.router.id)}
                                    className={r === entry ? 'border-pulse/50 bg-pulse/10 text-pulse' : ''}
                                >
                                    <span
                                        className={`size-1.5 rounded-full ${r.state.error ? 'bg-danger' : 'bg-pulse'}`}
                                    />
                                    {r.router.name}
                                </Button>
                            ))}
                        </div>
                    )}

                    {data && !entry && (
                        <Panel className="mx-auto mt-16 max-w-xl p-8 text-center">
                            <h1 className="text-lg font-semibold">No routers yet</h1>
                            <p className="mt-2 mb-5 text-sm text-soft">
                                Add your router to see every device connected to it, including phones and TVs that can't
                                run an agent. OpenWrt, MikroTik RouterOS and most routers with SNMP work.
                            </p>
                            <Button variant="primary" onClick={() => setForm('add')}>
                                + Add router
                            </Button>
                        </Panel>
                    )}

                    {data && entry && (
                        <RouterView
                            key={entry.router.id}
                            entry={entry}
                            now={data.now_ms}
                            onEdit={() => setForm('edit')}
                            onRemove={() => remove(entry)}
                        />
                    )}

                    {form && (
                        <RouterForm
                            key={`${form}-${gateway?.kind ?? ''}`}
                            router={form === 'edit' ? (entry?.router ?? null) : null}
                            gateway={gateway}
                            onClose={() => setForm(null)}
                            onSaved={() => {
                                setForm(null);
                                refresh();
                            }}
                        />
                    )}
                </main>
            )}
        </AppShell>
    );
}

function RouterView({
    entry,
    now,
    onEdit,
    onRemove,
}: {
    entry: RouterEntry;
    now: number;
    onEdit: () => void;
    onRemove: () => void;
}) {
    const { router, state } = entry;
    const { reading } = state;
    const [confirming, setConfirming] = useState(false);

    return (
        <div className="grid gap-3">
            <div className="flex flex-wrap items-center gap-3">
                <h1 className="text-lg font-semibold">{router.name}</h1>
                <Badge>{KIND_LABEL[router.kind]}</Badge>
                {state.error ? <Badge tone="danger">not reading</Badge> : <Badge tone="pulse">reading</Badge>}
                <span className="font-mono text-xs text-muted">{router.address}</span>
                <div className="ml-auto flex items-center gap-2">
                    <Button onClick={onEdit}>Edit</Button>
                    {confirming ? (
                        <>
                            <Button onClick={onRemove} className="border-danger/50 text-danger">
                                Remove this router
                            </Button>
                            <Button onClick={() => setConfirming(false)}>Keep</Button>
                        </>
                    ) : (
                        <Button onClick={() => setConfirming(true)}>Remove</Button>
                    )}
                </div>
            </div>

            {state.error && (
                <p className="rounded-lg border border-danger/50 bg-danger/10 px-3 py-2 text-sm text-danger">
                    {state.error}
                    {state.read_ms && ` Showing what it said ${ago(state.read_ms, now)} ago.`}
                </p>
            )}

            {reading ? (
                <div className={`grid gap-3 ${state.error ? 'opacity-60' : ''}`}>
                    <div className="grid gap-3 lg:grid-cols-3">
                        <SystemCard reading={reading} />
                        <InternetCard entry={entry} reading={reading} />
                        <WifiCard reading={reading} />
                    </div>
                    <Clients clients={reading.clients} agents={entry.agents} />
                    <Interfaces reading={reading} />
                    {reading.notes.map((note) => (
                        <p key={note} className="text-[13px] text-muted">
                            {note}
                        </p>
                    ))}
                </div>
            ) : (
                !state.error && <p className="py-16 text-center text-sm text-muted">Waiting for the first reading…</p>
            )}
        </div>
    );
}

function Card({ title, children }: { title: string; children: ReactNode }) {
    return (
        <Panel className="p-4">
            <h2 className="mb-3 font-mono text-[10.5px] tracking-widest text-muted uppercase">{title}</h2>
            {children}
        </Panel>
    );
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="grid grid-cols-[88px_minmax(0,1fr)] gap-2 py-0.5 text-[12.5px]">
            <dt className="text-muted">{label}</dt>
            <dd className="font-mono break-words text-text">{children}</dd>
        </div>
    );
}

function Gauge({ label, value, detail }: { label: string; value: number; detail: string }) {
    return (
        <div className="mb-2.5">
            <div className="mb-1 flex justify-between text-[12.5px]">
                <span className="text-muted">{label}</span>
                <span className="font-mono text-text">{detail}</span>
            </div>
            <Meter value={value} tone={usageTone(value)} />
        </div>
    );
}

function SystemCard({ reading }: { reading: Reading }) {
    const s = reading.system;
    return (
        <Card title="Router">
            {s.cpu_percent != null && (
                <Gauge label="CPU" value={s.cpu_percent} detail={`${Math.round(s.cpu_percent)}%`} />
            )}
            {s.memory_total != null && s.memory_used != null && (
                <Gauge
                    label="Memory"
                    value={percent(s.memory_used, s.memory_total)}
                    detail={`${bytes(s.memory_used)} of ${bytes(s.memory_total)}`}
                />
            )}
            {s.connections != null && s.connections_max != null && (
                <Gauge
                    label="Connections"
                    value={percent(s.connections, s.connections_max)}
                    detail={`${s.connections.toLocaleString()} of ${s.connections_max.toLocaleString()}`}
                />
            )}
            <dl>
                {s.hostname && <Fact label="Hostname">{s.hostname}</Fact>}
                {s.model && <Fact label="Model">{s.model}</Fact>}
                {s.os && <Fact label="System">{s.os}</Fact>}
                {s.uptime_secs != null && <Fact label="Uptime">{duration(s.uptime_secs)}</Fact>}
                {s.load_average && <Fact label="Load">{s.load_average.map((l) => l.toFixed(2)).join(' · ')}</Fact>}
                {s.celsius != null && <Fact label="Temperature">{Math.round(s.celsius)}°C</Fact>}
            </dl>
        </Card>
    );
}

function InternetCard({ entry, reading }: { entry: RouterEntry; reading: Reading }) {
    const { history } = entry.state;
    const links = reading.interfaces.filter((i) => i.is_wan);
    const down = links.reduce((sum, i) => sum + i.rx_bps, 0);
    const up = links.reduce((sum, i) => sum + i.tx_bps, 0);
    const peak = Math.max(1, ...history.flatMap((p) => [p.rx_bps, p.tx_bps]));

    return (
        <Card title="Internet">
            {links.length > 0 && (
                <div className="mb-3 grid grid-cols-2 gap-4">
                    <div>
                        <div className="text-[12.5px] text-muted">Down</div>
                        <div className="font-mono text-xl text-pulse">{rate(down)}</div>
                        <Sparkline points={history.map((p) => (p.rx_bps / peak) * 100)} color="text-pulse" />
                    </div>
                    <div>
                        <div className="text-[12.5px] text-muted">Up</div>
                        <div className="font-mono text-xl text-upload">{rate(up)}</div>
                        <Sparkline points={history.map((p) => (p.tx_bps / peak) * 100)} color="text-upload" />
                    </div>
                </div>
            )}
            {reading.wans.length === 0 && (
                <p className="text-sm text-muted">The router didn't report an internet connection.</p>
            )}
            {reading.wans.map((wan) => (
                <dl key={wan.name} className="border-t border-line/60 pt-2 not-first:mt-2">
                    <Fact label="Link">
                        {wan.name} <Badge tone={wan.up ? 'pulse' : 'danger'}>{wan.up ? 'up' : 'down'}</Badge>
                        {wan.proto && ` ${wan.proto}`}
                    </Fact>
                    {wan.addresses.length > 0 && <Fact label="Address">{wan.addresses.join(', ')}</Fact>}
                    {wan.gateway && <Fact label="Gateway">{wan.gateway}</Fact>}
                    {wan.dns.length > 0 && <Fact label="DNS">{wan.dns.join(', ')}</Fact>}
                    {wan.uptime_secs != null && <Fact label="Connected">{duration(wan.uptime_secs)}</Fact>}
                </dl>
            ))}
        </Card>
    );
}

function band(mhz: number): string {
    return mhz >= 5925 ? '6 GHz' : mhz >= 5000 ? '5 GHz' : '2.4 GHz';
}

function WifiCard({ reading }: { reading: Reading }) {
    const onWifi = reading.clients.filter((c) => c.signal_dbm != null).length;
    const online = reading.clients.filter((c) => c.online).length;
    return (
        <Card title="Clients and Wi-Fi">
            <div className="mb-3 grid grid-cols-2 gap-4">
                <div>
                    <div className="text-[12.5px] text-muted">Connected</div>
                    <div className="font-mono text-xl text-text">{online}</div>
                </div>
                <div>
                    <div className="text-[12.5px] text-muted">On Wi-Fi</div>
                    <div className="font-mono text-xl text-text">{onWifi}</div>
                </div>
            </div>
            {reading.wifi.length === 0 ? (
                <p className="text-sm text-muted">No Wi-Fi networks reported.</p>
            ) : (
                <ul className="grid gap-1.5 text-[13px]">
                    {reading.wifi.map((w) => (
                        <li key={w.device} className="flex items-baseline justify-between gap-3">
                            <span className="truncate text-text">{w.ssid ?? w.device}</span>
                            <span className="shrink-0 font-mono text-[11.5px] text-muted">
                                {w.frequency_mhz != null && `${band(w.frequency_mhz)} · `}
                                {w.channel != null && `ch ${w.channel} · `}
                                {w.clients} connected
                            </span>
                        </li>
                    ))}
                </ul>
            )}
        </Card>
    );
}

function Table({ heads, children }: { heads: string[]; children: ReactNode }) {
    return (
        <div className="overflow-x-auto">
            <table className="w-full text-[13px]">
                <thead>
                    <tr>
                        {heads.map((h) => (
                            <th
                                key={h}
                                className="px-3 py-2 text-left font-mono text-[10.5px] font-medium tracking-wider whitespace-nowrap text-muted uppercase"
                            >
                                {h}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody className="divide-y divide-line/70">{children}</tbody>
            </table>
        </div>
    );
}

function Clients({ clients, agents }: { clients: RouterClient[]; agents: Record<string, string> }) {
    const [search, setSearch] = useState('');
    const shown = useMemo(() => {
        const words = search.toLowerCase().split(/\s+/).filter(Boolean);
        return clients.filter((c) => {
            const text = [c.hostname, c.ip, c.mac, c.interface, agents[c.mac]].join(' ').toLowerCase();
            return words.every((w) => text.includes(w));
        });
    }, [clients, agents, search]);

    return (
        <Panel>
            <div className="flex items-center gap-3 border-b border-line px-3 py-2">
                <h2 className="text-sm font-semibold">Clients</h2>
                <span className="font-mono text-xs text-muted">
                    {shown.length === clients.length ? clients.length : `${shown.length} of ${clients.length}`}
                </span>
                <input
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder="Search name, IP, MAC…"
                    className="ml-auto w-64 rounded-lg border border-line bg-ink px-3 py-1.5 text-sm text-text outline-none placeholder:text-muted focus:border-pulse/60"
                />
            </div>
            <Table heads={['Client', 'Status', 'IP address', 'MAC address', 'Connection', 'Lease']}>
                {shown.map((c) => (
                    <tr key={c.mac} className="hover:bg-raised">
                        <td className="px-3 py-1.5 text-text">
                            {c.hostname ?? agents[c.mac] ?? <span className="text-muted">Unnamed</span>}{' '}
                            {agents[c.mac] && <Badge tone="pulse">agent</Badge>}
                        </td>
                        <td className="px-3 py-1.5">
                            {c.online == null ? (
                                <span className="text-muted">unknown</span>
                            ) : c.online ? (
                                <span className="text-pulse">connected</span>
                            ) : (
                                <span className="text-muted">away</span>
                            )}
                        </td>
                        <td className="px-3 py-1.5 font-mono text-xs text-soft">{c.ip ?? '–'}</td>
                        <td className="px-3 py-1.5 font-mono text-xs text-muted">{c.mac}</td>
                        <td className="px-3 py-1.5 font-mono text-xs text-soft">
                            {c.interface ?? '–'}
                            {c.signal_dbm != null && <Signal dbm={c.signal_dbm} />}
                            {c.tx_rate != null && (
                                <span className="text-muted" title="Wi-Fi link speed to the client">
                                    {' '}
                                    {Math.round(c.tx_rate / 1_000_000)} Mb/s
                                </span>
                            )}
                        </td>
                        <td className="px-3 py-1.5 font-mono text-xs text-muted">
                            {c.dhcp ? (c.lease_secs != null ? duration(c.lease_secs) : 'DHCP') : 'static'}
                        </td>
                    </tr>
                ))}
            </Table>
            {shown.length === 0 && (
                <p className="py-10 text-center text-sm text-muted">
                    {clients.length ? 'No clients match.' : 'The router reported no clients.'}
                </p>
            )}
        </Panel>
    );
}

function Signal({ dbm }: { dbm: number }) {
    const tone = dbm >= -60 ? 'text-pulse' : dbm >= -72 ? 'text-warn' : 'text-danger';
    return <span className={`ml-2 ${tone}`}>{dbm} dBm</span>;
}

function Interfaces({ reading }: { reading: Reading }) {
    return (
        <Panel>
            <div className="border-b border-line px-3 py-2 text-sm font-semibold">Interfaces</div>
            <Table heads={['Interface', 'Status', 'Addresses', 'In', 'Out', 'Received', 'Sent']}>
                {reading.interfaces.map((i) => (
                    <tr key={i.name} className="hover:bg-raised">
                        <td className="px-3 py-1.5 text-text">
                            {i.name} {i.is_wan && <Badge tone="cyan">internet</Badge>}{' '}
                            {i.wireless && <Badge>wi-fi</Badge>}
                        </td>
                        <td className="px-3 py-1.5">
                            <span className={i.up ? 'text-pulse' : 'text-muted'}>{i.up ? 'up' : 'down'}</span>
                            {i.up && i.speed_mbps != null && (
                                <span className="ml-2 font-mono text-xs text-muted">{i.speed_mbps} Mb/s</span>
                            )}
                        </td>
                        <td className="px-3 py-1.5 font-mono text-xs text-soft">{i.addresses.join(', ') || '–'}</td>
                        <td className="px-3 py-1.5 font-mono text-xs text-pulse">{rate(i.rx_bps)}</td>
                        <td className="px-3 py-1.5 font-mono text-xs text-upload">{rate(i.tx_bps)}</td>
                        <td className="px-3 py-1.5 font-mono text-xs text-soft">{bytes(i.rx_bytes)}</td>
                        <td className="px-3 py-1.5 font-mono text-xs text-soft">{bytes(i.tx_bytes)}</td>
                    </tr>
                ))}
            </Table>
        </Panel>
    );
}
