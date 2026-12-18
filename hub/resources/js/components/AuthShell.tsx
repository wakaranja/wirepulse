import type { ReactNode } from 'react';

import { Logo } from './ui';

export default function AuthShell({
    title,
    subtitle,
    children,
}: {
    title: string;
    subtitle: string;
    children: ReactNode;
}) {
    return (
        <div className="grid-bg flex min-h-screen items-center justify-center px-6">
            <div className="w-full max-w-sm">
                <Logo className="mb-8 justify-center" />
                <div className="rounded-2xl border border-pulse/25 bg-panel/90 p-7 glow backdrop-blur">
                    <h1 className="text-xl font-semibold">{title}</h1>
                    <p className="mt-1 mb-6 text-sm text-soft">{subtitle}</p>
                    {children}
                </div>
            </div>
        </div>
    );
}

export function Field({
    label,
    name,
    type = 'text',
    error,
    autoComplete,
}: {
    label: string;
    name: string;
    type?: string;
    error?: string;
    autoComplete?: string;
}) {
    return (
        <label className="mb-4 block">
            <span className="mb-1.5 block text-xs font-medium tracking-wide text-soft">{label}</span>
            <input
                name={name}
                type={type}
                autoComplete={autoComplete}
                className="w-full rounded-lg border border-line-strong bg-ink px-3 py-2 text-sm text-text outline-none transition focus:border-pulse focus:shadow-[0_0_0_3px_rgba(0,220,130,0.15)]"
            />
            {error && <span className="mt-1 block text-xs text-danger">{error}</span>}
        </label>
    );
}
