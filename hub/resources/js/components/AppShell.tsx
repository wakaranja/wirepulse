import { Link, router, usePage } from '@inertiajs/react';
import { type ReactNode, useEffect, useRef, useState } from 'react';

import { ago, rate } from '../lib/format';
import { type DeviceSummary, type Snapshot, type Status, useLive } from '../lib/live';
import { type Theme, useTheme } from '../lib/theme';
import { Button, LiveDot, Logo } from './ui';

interface Props {
    /** The page's own live stream, if it has one; otherwise the shell opens a plain one. */
    live?: { snapshot: Snapshot | null; status: Status };
    actions?: ReactNode;
    children: (theme: Theme) => ReactNode;
}

interface Toast {
    id: number;
    tone: 'down' | 'up';
    text: string;
}

/** Header, navigation and offline alerts shared by every signed-in page. */
export default function AppShell({ live, actions, children }: Props) {
    const own = useLive(null, null, !live);
    const { snapshot, status } = live ?? own;
    const [theme, toggleTheme] = useTheme();
    const toasts = useOfflineToasts(snapshot?.devices ?? null);
    const offline = (snapshot?.devices ?? []).filter((d) => !d.online);
    const url = usePage().url;

    return (
        <div className="grid-bg flex h-screen flex-col overflow-hidden">
            <header className="relative z-40 flex items-center gap-5 border-b border-line bg-ink/70 px-5 py-3 backdrop-blur">
                <Logo />
                <nav className="flex items-center gap-1 text-sm">
                    <NavLink href="/" active={url === '/' || url.startsWith('/?')}>
                        Live map
                    </NavLink>
                    <NavLink href="/routers" active={url.startsWith('/routers')}>
                        Routers
                    </NavLink>
                    <NavLink href="/history" active={url.startsWith('/history')}>
                        History
                    </NavLink>
                    <NavLink href="/reports" active={url.startsWith('/reports')}>
                        Reports
                    </NavLink>
                </nav>
                <LiveDot status={status} />
                <div className="flex items-baseline gap-4 font-mono">
                    <Stat label="Down" value={rate(snapshot?.totals.rx_bps ?? 0)} tone="text-pulse text-glow" />
                    <Stat label="Up" value={rate(snapshot?.totals.tx_bps ?? 0)} tone="text-upload" />
                </div>
                <OfflineBadge
                    offline={offline}
                    total={snapshot?.devices.length ?? 0}
                    now={snapshot?.ts_ms ?? Date.now()}
                />
                {!!snapshot?.exposed_http && (
                    <span className="hidden items-center gap-2 rounded-lg border border-danger/50 bg-danger/10 px-2.5 py-1 text-xs text-danger xl:flex">
                        <span className="size-1.5 rounded-full bg-danger shadow-[0_0_8px_var(--color-danger)]" />
                        {snapshot.exposed_http} plain HTTP to internet
                    </span>
                )}
                <div className="ml-auto flex items-center gap-2">
                    <Button
                        onClick={toggleTheme}
                        className="px-2.5"
                        title={theme === 'dark' ? 'Light mode' : 'Dark mode'}
                    >
                        {theme === 'dark' ? '☀' : '☾'}
                    </Button>
                    {actions}
                    <Button onClick={() => router.post('/logout')}>Log out</Button>
                </div>
            </header>

            {children(theme)}

            <div className="pointer-events-none fixed right-5 bottom-5 z-[60] flex w-80 flex-col gap-2">
                {toasts.map((t) => (
                    <div
                        key={t.id}
                        className={`pointer-events-auto flex items-center gap-3 rounded-xl border bg-panel/95 px-4 py-3 text-sm shadow-xl backdrop-blur ${
                            t.tone === 'down' ? 'border-danger/50' : 'border-pulse/50'
                        }`}
                    >
                        <span
                            className={`size-2 shrink-0 rounded-full ${t.tone === 'down' ? 'bg-danger shadow-[0_0_8px_var(--color-danger)]' : 'bg-pulse shadow-[0_0_8px_var(--color-pulse)]'}`}
                        />
                        <span className="text-text">{t.text}</span>
                    </div>
                ))}
            </div>
        </div>
    );
}

/** Pop a notice when a device goes offline or comes back. */
function useOfflineToasts(devices: DeviceSummary[] | null): Toast[] {
    const [toasts, setToasts] = useState<Toast[]>([]);
    const previous = useRef<Map<string, boolean> | null>(null);
    const next = useRef(1);

    useEffect(() => {
        if (!devices) return;
        const current = new Map(devices.map((d) => [d.id, d.online]));
        const before = previous.current;
        previous.current = current;
        if (!before) return;

        const fresh: Toast[] = [];
        for (const d of devices) {
            const was = before.get(d.id);
            if (was === true && !d.online)
                fresh.push({ id: next.current++, tone: 'down', text: `${d.name} went offline` });
            if (was === false && d.online)
                fresh.push({ id: next.current++, tone: 'up', text: `${d.name} is back online` });
        }
        if (!fresh.length) return;

        setToasts((list) => [...list, ...fresh].slice(-5));
        for (const toast of fresh) {
            window.setTimeout(
                () => setToasts((list) => list.filter((t) => t.id !== toast.id)),
                toast.tone === 'down' ? 12_000 : 6_000,
            );
        }
    }, [devices]);

    return toasts;
}

function OfflineBadge({ offline, total, now }: { offline: DeviceSummary[]; total: number; now: number }) {
    const [open, setOpen] = useState(false);
    if (!total) return null;

    if (!offline.length) {
        return <span className="hidden font-mono text-[11px] text-muted lg:inline">{total} online</span>;
    }

    return (
        <div className="relative">
            <button
                onClick={() => setOpen(!open)}
                className="flex items-center gap-2 rounded-lg border border-danger/40 bg-danger/10 px-2.5 py-1 text-xs text-danger"
            >
                <span className="size-1.5 rounded-full bg-danger" />
                {offline.length} offline
            </button>
            {open && (
                <div className="absolute top-9 left-0 z-50 w-72 overflow-hidden rounded-xl border border-line bg-panel shadow-xl">
                    <div className="border-b border-line px-4 py-2 font-mono text-[10.5px] tracking-widest text-muted uppercase">
                        Offline devices
                    </div>
                    <ul className="max-h-72 overflow-y-auto">
                        {offline.map((d) => (
                            <li
                                key={d.id}
                                className="flex items-center justify-between gap-3 border-b border-line/60 px-4 py-2 text-sm"
                            >
                                <span className="truncate text-text">{d.name}</span>
                                <span className="shrink-0 font-mono text-[11px] text-muted">
                                    {d.last_seen_ms ? `seen ${ago(d.last_seen_ms, now)} ago` : 'never'}
                                </span>
                            </li>
                        ))}
                    </ul>
                </div>
            )}
        </div>
    );
}

function NavLink({ href, active, children }: { href: string; active: boolean; children: ReactNode }) {
    return (
        <Link
            href={href}
            className={`rounded-md px-2.5 py-1 transition ${active ? 'bg-pulse/10 text-pulse' : 'text-soft hover:text-text'}`}
        >
            {children}
        </Link>
    );
}

function Stat({ label, value, tone }: { label: string; value: string; tone: string }) {
    return (
        <div className="flex items-baseline gap-1.5">
            <span className="text-[10px] tracking-widest text-muted uppercase">{label}</span>
            <span className={`text-base font-medium tabular-nums ${tone}`}>{value}</span>
        </div>
    );
}
