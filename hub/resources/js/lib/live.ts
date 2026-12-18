import { useEffect, useRef, useState } from 'react';

export interface Traffic {
    rx_bps: number;
    tx_bps: number;
    rx_bytes: number;
    tx_bytes: number;
}

export interface Connection {
    id: number;
    transport: 'tcp' | 'udp';
    direction: 'outbound' | 'inbound';
    local_ip: string;
    local_port: number;
    remote_ip: string;
    remote_port: number;
    remote_host: string | null;
    remote_is_local: boolean;
    app_protocol: string | null;
    /** Latest HTTP request on a plain-HTTP connection. */
    http_method?: string | null;
    http_path?: string | null;
    app: string;
    pid: number | null;
    state: string | null;
    traffic: Traffic;
    first_seen_ms: number;
    last_seen_ms: number;
}

export interface AppStat {
    name: string;
    pids: number[];
    exe: string | null;
    traffic: Traffic;
    connections: number;
    plaintext_http: boolean;
}

export interface DeviceSummary {
    id: string;
    name: string;
    hostname: string;
    os: string;
    os_version: string;
    arch: string;
    agent_version: string;
    addresses: string[];
    online: boolean;
    is_hub: boolean;
    last_seen_ms: number;
    mode: 'full' | 'sockets' | null;
    totals: Traffic;
    app_count: number;
    connection_count: number;
    exposed_http: number;
    exposed_rx_bps: number;
    exposed_tx_bps: number;
    top_apps: { name: string; rx_bps: number; tx_bps: number; plaintext_http: boolean }[];
    /** How the machine itself is doing. Null for devices whose agent predates system stats. */
    system?: SystemStats | null;
}

export interface SystemStats {
    cpu_brand: string;
    cpu_physical_cores: number | null;
    cpu_logical_cores: number;
    cpu_frequency_mhz: number;
    cpu_usage: number;
    cpu_per_core: number[];
    load_average: [number, number, number] | null;
    memory_total: number;
    memory_used: number;
    swap_total: number;
    swap_used: number;
    uptime_secs: number;
    boot_time_secs: number;
    kernel_version: string;
    process_count: number;
    disks: DiskStat[];
    temperatures: TemperatureReading[];
    cpu_celsius?: number | null;
    battery: { percent: number; state: 'charging' | 'discharging' | 'full' | 'unknown' } | null;
}

export interface DiskStat {
    name: string;
    mount_point: string;
    file_system: string;
    kind: string;
    total_bytes: number;
    available_bytes: number;
    removable: boolean;
}

export interface TemperatureReading {
    label: string;
    celsius: number;
    critical_celsius: number | null;
}

export interface LogEntry {
    device_id: string;
    device_name: string;
    kind: 'opened' | 'closed';
    ts_ms: number;
    connection: Connection;
}

export interface Snapshot {
    ts_ms: number;
    totals: Traffic;
    exposed_http: number;
    devices: DeviceSummary[];
    device: { id: string; apps: AppStat[]; connections: Connection[] } | null;
    log: LogEntry[];
}

export type Status = 'connecting' | 'live' | 'lost';

/** Unencrypted HTTP to a host outside the local network. */
export function isExposedHttp(c: Connection): boolean {
    return !c.remote_is_local && c.app_protocol === 'http';
}

/** Subscribe to the hub's one-second snapshots, narrowed to a device and app when given. */
export function useLive(
    device: string | null,
    app: string | null,
    enabled = true,
): { snapshot: Snapshot | null; status: Status } {
    const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
    const [status, setStatus] = useState<Status>('connecting');
    const lastMessage = useRef(0);

    useEffect(() => {
        if (!enabled) return;
        const params = new URLSearchParams();
        if (device) params.set('device', device);
        if (app) params.set('app', app);
        const source = new EventSource(`/live${params.size ? `?${params}` : ''}`);

        source.addEventListener('update', (event) => {
            if (event.data === '</stream>') return;
            lastMessage.current = Date.now();
            setStatus('live');
            setSnapshot(JSON.parse(event.data) as Snapshot);
        });
        source.addEventListener('error', () => setStatus('lost'));

        const watchdog = window.setInterval(() => {
            if (lastMessage.current && Date.now() - lastMessage.current > 5000) setStatus('lost');
        }, 1000);

        return () => {
            window.clearInterval(watchdog);
            source.close();
        };
    }, [device, app, enabled]);

    return { snapshot, status };
}
