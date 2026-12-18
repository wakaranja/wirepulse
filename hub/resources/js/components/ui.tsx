import type { ReactNode } from 'react';

export function Logo({ className = '' }: { className?: string }) {
    return (
        <div className={`flex items-center gap-2.5 ${className}`}>
            <svg viewBox="0 0 32 32" className="size-7" aria-hidden>
                <rect width="32" height="32" rx="7" className="fill-panel stroke-line-strong" strokeWidth="1" />
                <path
                    d="M3 17h6l3-8 5 15 4-11 2 4h6"
                    fill="none"
                    stroke="var(--color-pulse)"
                    strokeWidth="2.6"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    style={{ filter: 'drop-shadow(0 0 4px var(--color-pulse))' }}
                />
            </svg>
            <span className="text-[17px] font-semibold tracking-tight text-text">
                Wire<span className="text-pulse text-glow">Pulse</span>
            </span>
        </div>
    );
}

export function LiveDot({ status }: { status: 'connecting' | 'live' | 'lost' }) {
    const color = status === 'live' ? 'bg-pulse' : status === 'lost' ? 'bg-danger' : 'bg-warn';
    const label = status === 'live' ? 'Live' : status === 'lost' ? 'Reconnecting' : 'Connecting';
    return (
        <span className="inline-flex items-center gap-2 font-mono text-[11px] tracking-widest text-soft uppercase">
            <span className="relative flex size-2">
                {status === 'live' && (
                    <span className={`absolute inline-flex size-full rounded-full ${color} animate-live`} />
                )}
                <span className={`relative inline-flex size-2 rounded-full ${color}`} />
            </span>
            {label}
        </span>
    );
}

export function Panel({ children, className = '' }: { children: ReactNode; className?: string }) {
    return <div className={`rounded-xl border border-line bg-panel/80 backdrop-blur ${className}`}>{children}</div>;
}

export function Badge({
    children,
    tone = 'muted',
}: {
    children: ReactNode;
    tone?: 'muted' | 'pulse' | 'danger' | 'warn' | 'cyan';
}) {
    const tones = {
        muted: 'border-line-strong text-soft',
        pulse: 'border-pulse/40 text-pulse bg-pulse/10',
        danger: 'border-danger/50 text-danger bg-danger/10',
        warn: 'border-warn/40 text-warn bg-warn/10',
        cyan: 'border-upload/40 text-upload bg-upload/10',
    };
    return (
        <span
            className={`inline-flex items-center rounded-md border px-1.5 py-px font-mono text-[10.5px] uppercase ${tones[tone]}`}
        >
            {children}
        </span>
    );
}

export function Button({
    children,
    onClick,
    variant = 'ghost',
    type = 'button',
    disabled,
    className = '',
    title,
}: {
    children: ReactNode;
    title?: string;
    onClick?: () => void;
    variant?: 'ghost' | 'primary';
    type?: 'button' | 'submit';
    disabled?: boolean;
    className?: string;
}) {
    const styles =
        variant === 'primary'
            ? 'bg-pulse text-ink font-semibold hover:bg-pulse-bright glow'
            : 'border border-line-strong text-soft hover:text-text hover:border-pulse/50';
    return (
        <button
            type={type}
            onClick={onClick}
            disabled={disabled}
            title={title}
            className={`inline-flex items-center gap-2 rounded-lg px-3 py-1.5 text-sm transition disabled:opacity-50 ${styles} ${className}`}
        >
            {children}
        </button>
    );
}

/** A small bar showing download (green) and upload (cyan) against the largest value in the list. */
export function RateBar({ rx, tx, max }: { rx: number; tx: number; max: number }) {
    const scale = (v: number) =>
        max > 0 ? Math.max(v > 0 ? 2 : 0, (Math.log10(1 + v) / Math.log10(1 + max)) * 100) : 0;
    return (
        <div className="flex h-1 w-full gap-0.5 overflow-hidden rounded-full bg-line">
            <div
                className="h-full rounded-full bg-pulse shadow-[0_0_6px_var(--color-pulse)]"
                style={{ width: `${scale(rx) / 2}%` }}
            />
            <div
                className="h-full rounded-full bg-upload shadow-[0_0_6px_var(--color-upload)]"
                style={{ width: `${scale(tx) / 2}%` }}
            />
        </div>
    );
}

/** Copy text, falling back to a hidden textarea where the Clipboard API is missing (plain http on a LAN). */
export function copyText(text: string) {
    if (window.isSecureContext && navigator.clipboard) {
        void navigator.clipboard.writeText(text);
        return;
    }
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    document.execCommand('copy');
    area.remove();
}
