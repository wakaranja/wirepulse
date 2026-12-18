import { useState } from 'react';

import { ago, bytes } from '../lib/format';
import type { DeviceSummary, SystemStats } from '../lib/live';
import {
    HEAT_LABEL,
    type Tone,
    diskUsed,
    duration,
    fullestDisk,
    heat,
    heatTone,
    percent,
    usageTone,
} from '../lib/vitals';
import { Badge } from './ui';

/** Recent CPU and memory use for one device, oldest first, 0–100. */
export interface VitalsHistory {
    cpu: number[];
    memory: number[];
}

const BAR: Record<Tone, string> = {
    ok: 'bg-pulse shadow-[0_0_6px_var(--color-pulse)]',
    warn: 'bg-warn shadow-[0_0_6px_var(--color-warn)]',
    danger: 'bg-danger shadow-[0_0_6px_var(--color-danger)]',
};
const TEXT: Record<Tone, string> = { ok: 'text-pulse', warn: 'text-warn', danger: 'text-danger' };
const BADGE: Record<Tone, 'pulse' | 'warn' | 'danger'> = { ok: 'pulse', warn: 'warn', danger: 'danger' };

export function Meter({ value, tone }: { value: number; tone: Tone }) {
    return (
        <div className="h-1.5 w-full overflow-hidden rounded-full bg-line">
            <div className={`h-full rounded-full transition-[width] ${BAR[tone]}`} style={{ width: `${value}%` }} />
        </div>
    );
}

/** A small filled line of 0–100 values, coloured by tone unless a text colour class is given. */
export function Sparkline({ points, tone = 'ok', color }: { points: number[]; tone?: Tone; color?: string }) {
    if (points.length < 2) return <div className="h-8" />;
    const width = 120;
    const height = 32;
    const step = width / Math.max(1, points.length - 1);
    const path = points
        .map((p, i) => `${i ? 'L' : 'M'}${(i * step).toFixed(1)},${(height - (p / 100) * height).toFixed(1)}`)
        .join(' ');
    return (
        <svg
            viewBox={`0 0 ${width} ${height}`}
            preserveAspectRatio="none"
            className={`h-8 w-full ${color ?? TEXT[tone]}`}
        >
            <path d={`${path} L${width},${height} L0,${height} Z`} fill="currentColor" opacity={0.12} />
            <path d={path} fill="none" stroke="currentColor" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
        </svg>
    );
}

function Section({ title, aside, children }: { title: string; aside?: React.ReactNode; children: React.ReactNode }) {
    return (
        <section className="border-b border-line/60 px-4 py-3">
            <div className="mb-2 flex items-baseline justify-between gap-2">
                <h4 className="font-mono text-[10.5px] tracking-widest text-muted uppercase">{title}</h4>
                {aside && <span className="truncate font-mono text-[11px] text-soft">{aside}</span>}
            </div>
            {children}
        </section>
    );
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
    return (
        <div className="grid grid-cols-[84px_minmax(0,1fr)] gap-2 py-0.5 text-[12px]">
            <dt className="text-muted">{label}</dt>
            <dd className="font-mono break-words text-text">{children}</dd>
        </div>
    );
}

/** Everything known about a device's hardware and health, for the device level of the dashboard. */
export function SystemPanel({
    device,
    history,
    now,
}: {
    device: DeviceSummary;
    history: VitalsHistory | undefined;
    now: number;
}) {
    const [allSensors, setAllSensors] = useState(false);
    const stats = device.system;

    if (!stats) {
        return (
            <div className="px-4 py-3 text-[12.5px] text-soft">
                {device.online
                    ? 'This agent does not report system stats. Update it to see CPU, memory, heat and storage.'
                    : 'No system stats while this device is offline.'}
                <OsFacts device={device} stats={null} />
            </div>
        );
    }

    const memory = percent(stats.memory_used, stats.memory_total);
    const swap = percent(stats.swap_used, stats.swap_total);
    const h = heat(stats);
    const sensors = allSensors ? stats.temperatures : stats.temperatures.slice(0, 5);
    const cores = stats.cpu_physical_cores
        ? `${stats.cpu_physical_cores} cores · ${stats.cpu_logical_cores} threads`
        : `${stats.cpu_logical_cores} threads`;

    return (
        <div className={device.online ? '' : 'opacity-60'}>
            {!device.online && (
                <p className="px-4 pt-3 text-[11.5px] text-warn">
                    Last known state, {ago(device.last_seen_ms, now)} ago.
                </p>
            )}

            <Section
                title="CPU"
                aside={stats.cpu_frequency_mhz ? `${(stats.cpu_frequency_mhz / 1000).toFixed(2)} GHz` : undefined}
            >
                <div className="flex items-end gap-3">
                    <span className={`font-mono text-2xl ${TEXT[usageTone(stats.cpu_usage)]}`}>
                        {Math.round(stats.cpu_usage)}%
                    </span>
                    <div className="min-w-0 flex-1">
                        <Sparkline points={history?.cpu ?? []} tone={usageTone(stats.cpu_usage)} />
                    </div>
                </div>
                <div className="mt-2 flex h-6 items-end gap-px" title="Use of each core">
                    {stats.cpu_per_core.map((value, i) => (
                        <div
                            key={i}
                            className="flex h-full flex-1 items-end rounded-sm bg-line"
                            title={`Core ${i}: ${Math.round(value)}%`}
                        >
                            <div
                                className={`w-full rounded-sm ${BAR[usageTone(value)]}`}
                                style={{ height: `${Math.max(4, value)}%` }}
                            />
                        </div>
                    ))}
                </div>
                <p className="mt-2 truncate text-[11.5px] text-soft" title={stats.cpu_brand}>
                    {stats.cpu_brand || 'Unknown CPU'}
                </p>
                <p className="font-mono text-[11px] text-muted">
                    {cores}
                    {stats.load_average && ` · load ${stats.load_average.map((l) => l.toFixed(2)).join(' ')}`}
                </p>
            </Section>

            <Section title="Memory" aside={`${bytes(stats.memory_used)} / ${bytes(stats.memory_total)}`}>
                <div className="flex items-end gap-3">
                    <span className={`font-mono text-2xl ${TEXT[usageTone(memory)]}`}>{Math.round(memory)}%</span>
                    <div className="min-w-0 flex-1">
                        <Sparkline points={history?.memory ?? []} tone={usageTone(memory)} />
                    </div>
                </div>
                {stats.swap_total > 0 && (
                    <div className="mt-2">
                        <div className="mb-1 flex justify-between font-mono text-[11px] text-muted">
                            <span>swap</span>
                            <span>
                                {bytes(stats.swap_used)} / {bytes(stats.swap_total)}
                            </span>
                        </div>
                        <Meter value={swap} tone={usageTone(swap, 50, 80)} />
                    </div>
                )}
            </Section>

            <Section
                title="Heat"
                aside={
                    h ? (
                        <Badge tone={BADGE[heatTone(h.level)]}>
                            {HEAT_LABEL[h.level]} · {Math.round(h.celsius)}°C
                        </Badge>
                    ) : undefined
                }
            >
                {stats.temperatures.length === 0 ? (
                    <p className="text-[12px] text-muted">
                        No temperature sensors readable. Windows needs the agent running as administrator, and many
                        virtual machines have none.
                    </p>
                ) : (
                    <>
                        <ul className="grid gap-1">
                            {sensors.map((t, i) => {
                                const tone = t.critical_celsius
                                    ? usageTone(percent(t.celsius, t.critical_celsius), 80, 95)
                                    : 'ok';
                                return (
                                    <li
                                        key={`${t.label}${i}`}
                                        className="flex items-center justify-between gap-2 text-[12px]"
                                    >
                                        <span className="truncate text-soft" title={t.label}>
                                            {t.label}
                                        </span>
                                        <span
                                            className={`shrink-0 font-mono ${tone === 'ok' ? 'text-text' : TEXT[tone]}`}
                                        >
                                            {t.celsius.toFixed(0)}°C
                                            {t.critical_celsius && (
                                                <span className="text-muted"> / {t.critical_celsius.toFixed(0)}</span>
                                            )}
                                        </span>
                                    </li>
                                );
                            })}
                        </ul>
                        {stats.temperatures.length > 5 && (
                            <button
                                onClick={() => setAllSensors(!allSensors)}
                                className="mt-1.5 font-mono text-[11px] text-soft hover:text-pulse"
                            >
                                {allSensors ? 'fewer sensors' : `all ${stats.temperatures.length} sensors`}
                            </button>
                        )}
                    </>
                )}
            </Section>

            <Section
                title="Storage"
                aside={
                    stats.disks.length ? `${stats.disks.length} volume${stats.disks.length > 1 ? 's' : ''}` : undefined
                }
            >
                {stats.disks.length === 0 ? (
                    <p className="text-[12px] text-muted">No volumes reported.</p>
                ) : (
                    <ul className="grid gap-2.5">
                        {stats.disks.map((d) => {
                            const used = diskUsed(d);
                            const tone = usageTone(used, 85, 95);
                            return (
                                <li key={`${d.name}${d.mount_point}`}>
                                    <div className="mb-1 flex items-baseline justify-between gap-2 text-[12px]">
                                        <span className="truncate font-mono text-text" title={d.name}>
                                            {d.mount_point}
                                        </span>
                                        <span
                                            className={`shrink-0 font-mono ${tone === 'ok' ? 'text-soft' : TEXT[tone]}`}
                                        >
                                            {Math.round(used)}%
                                        </span>
                                    </div>
                                    <Meter value={used} tone={tone} />
                                    <div className="mt-0.5 flex justify-between font-mono text-[10.5px] text-muted">
                                        <span>
                                            {d.file_system}
                                            {d.kind !== 'unknown' && ` · ${d.kind}`}
                                            {d.removable && ' · removable'}
                                        </span>
                                        <span>
                                            {bytes(d.available_bytes)} free of {bytes(d.total_bytes)}
                                        </span>
                                    </div>
                                </li>
                            );
                        })}
                    </ul>
                )}
            </Section>

            {stats.battery && (
                <Section title="Battery" aside={stats.battery.state}>
                    <div className="flex items-center gap-3">
                        <span
                            className={`font-mono text-lg ${TEXT[batteryTone(stats.battery.percent, stats.battery.state)]}`}
                        >
                            {Math.round(stats.battery.percent)}%
                        </span>
                        <div className="flex-1">
                            <Meter
                                value={stats.battery.percent}
                                tone={batteryTone(stats.battery.percent, stats.battery.state)}
                            />
                        </div>
                    </div>
                </Section>
            )}

            <div className="px-4 py-3">
                <OsFacts device={device} stats={stats} />
            </div>
        </div>
    );
}

function batteryTone(value: number, state: string): Tone {
    if (state === 'charging' || state === 'full') return 'ok';
    return value <= 10 ? 'danger' : value <= 25 ? 'warn' : 'ok';
}

function OsFacts({ device, stats }: { device: DeviceSummary; stats: SystemStats | null }) {
    return (
        <dl className="mt-1">
            <Fact label="OS">
                {device.os} {device.os_version}
            </Fact>
            {stats?.kernel_version && <Fact label="Kernel">{stats.kernel_version}</Fact>}
            <Fact label="Arch">{device.arch}</Fact>
            <Fact label="Hostname">{device.hostname}</Fact>
            {stats && <Fact label="Uptime">{duration(stats.uptime_secs)}</Fact>}
            {stats && stats.boot_time_secs > 0 && (
                <Fact label="Booted">{new Date(stats.boot_time_secs * 1000).toLocaleString()}</Fact>
            )}
            {stats && stats.process_count > 0 && <Fact label="Processes">{stats.process_count}</Fact>}
            <Fact label="Addresses">{device.addresses.join(', ') || '—'}</Fact>
            <Fact label="Agent">{device.agent_version}</Fact>
        </dl>
    );
}

/** Three small gauges for a device row in the side list: CPU, memory and storage, plus heat. */
export function VitalsStrip({ stats }: { stats: SystemStats }) {
    const memory = percent(stats.memory_used, stats.memory_total);
    const disk = fullestDisk(stats);
    const diskValue = disk ? diskUsed(disk) : null;
    const h = heat(stats);
    const gauges: [string, number, Tone, string][] = [
        ['cpu', stats.cpu_usage, usageTone(stats.cpu_usage), `CPU ${Math.round(stats.cpu_usage)}%`],
        ['ram', memory, usageTone(memory), `Memory ${Math.round(memory)}% of ${bytes(stats.memory_total)}`],
    ];
    if (disk && diskValue != null)
        gauges.push([
            'disk',
            diskValue,
            usageTone(diskValue, 85, 95),
            `${disk.mount_point} ${Math.round(diskValue)}% full, ${bytes(disk.available_bytes)} free`,
        ]);
    return (
        <div className="flex items-center gap-2.5 font-mono text-[10px] text-muted">
            {gauges.map(([label, value, tone, title]) => (
                <span key={label} className="flex min-w-0 flex-1 items-center gap-1" title={title}>
                    <span className="shrink-0 uppercase">{label}</span>
                    <span className="min-w-6 flex-1">
                        <Meter value={value} tone={tone} />
                    </span>
                    <span className={`shrink-0 ${tone === 'ok' ? 'text-soft' : TEXT[tone]}`}>{Math.round(value)}%</span>
                </span>
            ))}
            {h && (
                <span
                    className={`shrink-0 ${heatTone(h.level) === 'ok' ? 'text-soft' : TEXT[heatTone(h.level)]}`}
                    title={`${HEAT_LABEL[h.level]}: CPU at ${h.celsius.toFixed(0)}°C`}
                >
                    {Math.round(h.celsius)}°
                </span>
            )}
        </div>
    );
}
