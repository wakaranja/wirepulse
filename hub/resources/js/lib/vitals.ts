import type { DiskStat, SystemStats } from './live';

export type Heat = 'cool' | 'warm' | 'hot' | 'critical';

/** Colour tone for a level: normal, warning or danger. */
export type Tone = 'ok' | 'warn' | 'danger';

export const HEAT_LABEL: Record<Heat, string> = { cool: 'Cool', warm: 'Warm', hot: 'Hot', critical: 'Critical' };

/**
 * Heat level from the CPU's own sensor. Bands suit desktop and laptop CPUs, which throttle
 * somewhere between 90 and 105 °C; a sensor's own critical point moves "critical" earlier.
 */
export function heat(stats: SystemStats): { level: Heat; celsius: number } | null {
    const celsius = stats.cpu_celsius ?? stats.temperatures[0]?.celsius;
    if (celsius == null) return null;
    const critical = stats.temperatures.find((t) => t.celsius === celsius)?.critical_celsius ?? null;
    let level: Heat = 'cool';
    if (celsius >= 90 || (critical != null && celsius >= critical - 5)) level = 'critical';
    else if (celsius >= 80) level = 'hot';
    else if (celsius >= 65) level = 'warm';
    return { level, celsius };
}

export function heatTone(level: Heat): Tone {
    return level === 'critical' ? 'danger' : level === 'hot' ? 'warn' : 'ok';
}

/** Share used, 0–100. */
export function percent(used: number, total: number): number {
    return total > 0 ? Math.min(100, Math.max(0, (used / total) * 100)) : 0;
}

/** Tone for a usage gauge: amber from 80 %, red from 90 %. */
export function usageTone(value: number, warn = 80, danger = 90): Tone {
    return value >= danger ? 'danger' : value >= warn ? 'warn' : 'ok';
}

export function diskUsed(disk: DiskStat): number {
    return percent(disk.total_bytes - disk.available_bytes, disk.total_bytes);
}

/** The disk closest to full, which is the one worth showing in a summary. */
export function fullestDisk(stats: SystemStats): DiskStat | null {
    return stats.disks.reduce<DiskStat | null>(
        (worst, d) => (!worst || diskUsed(d) > diskUsed(worst) ? d : worst),
        null,
    );
}

export function duration(seconds: number): string {
    const days = Math.floor(seconds / 86_400);
    const hours = Math.floor((seconds % 86_400) / 3_600);
    const minutes = Math.floor((seconds % 3_600) / 60);
    if (days > 0) return `${days}d ${hours}h`;
    if (hours > 0) return `${hours}h ${minutes}m`;
    return `${minutes}m`;
}

/** One-line summary for map labels: "CPU 12% · RAM 48% · 66°C", naming the disk once it is nearly full. */
export function vitalsLine(stats: SystemStats): string {
    const parts = [
        `CPU ${Math.round(stats.cpu_usage)}%`,
        `RAM ${Math.round(percent(stats.memory_used, stats.memory_total))}%`,
    ];
    const disk = fullestDisk(stats);
    if (disk && usageTone(diskUsed(disk), 85, 95) !== 'ok') parts.push(`DISK ${Math.round(diskUsed(disk))}%`);
    const h = heat(stats);
    if (h) parts.push(`${Math.round(h.celsius)}°C`);
    return parts.join(' · ');
}

/** The worst tone across CPU, memory, heat and storage, for colouring a summary. */
export function worstTone(stats: SystemStats): Tone {
    const tones: Tone[] = [usageTone(stats.cpu_usage), usageTone(percent(stats.memory_used, stats.memory_total))];
    const h = heat(stats);
    if (h) tones.push(heatTone(h.level));
    const disk = fullestDisk(stats);
    if (disk) tones.push(usageTone(diskUsed(disk), 85, 95));
    return tones.includes('danger') ? 'danger' : tones.includes('warn') ? 'warn' : 'ok';
}
