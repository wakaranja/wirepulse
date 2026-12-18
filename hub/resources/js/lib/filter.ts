import type { Connection, LogEntry } from './live';

export interface Filter {
    text: string;
    protocol: 'all' | 'http' | 'tls' | 'quic' | 'dns' | 'other';
    direction: 'all' | 'outbound' | 'inbound';
    method: 'all' | 'GET' | 'POST' | 'other';
    event: 'all' | 'opened' | 'closed';
    exposedOnly: boolean;
}

export const emptyFilter: Filter = {
    text: '',
    protocol: 'all',
    direction: 'all',
    method: 'all',
    event: 'all',
    exposedOnly: false,
};

export function isFiltering(f: Filter): boolean {
    return (
        f.text.trim() !== '' ||
        f.protocol !== 'all' ||
        f.direction !== 'all' ||
        f.method !== 'all' ||
        f.event !== 'all' ||
        f.exposedOnly
    );
}

/** Whether a connection passes the filter. Text matches app, hosts, addresses, ports, protocol, method and path. */
export function matchesConnection(c: Connection, f: Filter, extra = ''): boolean {
    if (f.direction !== 'all' && c.direction !== f.direction) return false;
    if (f.exposedOnly && (c.remote_is_local || c.app_protocol !== 'http')) return false;

    const protocol = c.app_protocol ?? '';
    if (
        f.protocol === 'other'
            ? ['http', 'tls', 'quic', 'dns'].includes(protocol)
            : f.protocol !== 'all' && protocol !== f.protocol
    ) {
        return false;
    }

    const method = c.http_method ?? '';
    if (
        f.method === 'other'
            ? !method || method === 'GET' || method === 'POST'
            : f.method !== 'all' && method !== f.method
    ) {
        return false;
    }

    const words = f.text.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return true;
    const haystack = [
        c.app,
        c.pid ?? '',
        c.remote_host ?? '',
        c.remote_ip,
        `${c.remote_ip}:${c.remote_port}`,
        c.local_ip,
        `${c.local_ip}:${c.local_port}`,
        c.transport,
        protocol,
        method,
        c.http_path ?? '',
        c.state ?? '',
        c.direction,
        extra,
    ]
        .join(' ')
        .toLowerCase();
    return words.every((w) => haystack.includes(w));
}

export function matchesLog(e: LogEntry, f: Filter): boolean {
    if (f.event !== 'all' && e.kind !== f.event) return false;
    return matchesConnection(e.connection, f, e.device_name);
}
