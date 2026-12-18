/** Bytes per second as bits per second, the unit internet plans use. */
export function rate(bytesPerSecond: number): string {
    const bits = bytesPerSecond * 8;
    if (bits < 1_000) return `${bits.toFixed(0)} b/s`;
    if (bits < 1_000_000) return `${(bits / 1_000).toFixed(bits < 10_000 ? 1 : 0)} Kb/s`;
    if (bits < 1_000_000_000) return `${(bits / 1_000_000).toFixed(bits < 10_000_000 ? 2 : 1)} Mb/s`;
    return `${(bits / 1_000_000_000).toFixed(2)} Gb/s`;
}

export function bytes(count: number): string {
    if (count < 1024) return `${count} B`;
    const units = ['KB', 'MB', 'GB', 'TB'];
    let value = count / 1024;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
        value /= 1024;
        unit++;
    }
    return `${value.toFixed(value < 10 ? 1 : 0)} ${units[unit]}`;
}

export function clock(ms: number): string {
    return new Date(ms).toLocaleTimeString([], { hour12: false });
}

export function ago(ms: number, now: number): string {
    const seconds = Math.max(0, Math.round((now - ms) / 1000));
    if (seconds < 60) return `${seconds}s`;
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `${minutes}m`;
    const hours = Math.round(minutes / 60);
    if (hours < 48) return `${hours}h`;
    return `${Math.round(hours / 24)}d`;
}

export function endpoint(ip: string, port: number): string {
    return ip.includes(':') ? `[${ip}]:${port}` : `${ip}:${port}`;
}
