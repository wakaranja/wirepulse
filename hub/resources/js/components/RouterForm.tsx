import { useForm } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useEffect, useState } from 'react';

import {
    type Gateway,
    KIND_LABEL,
    type NetworkRouter,
    type RouterKind,
    randomPassword,
    setupCommands,
} from '../lib/routers';
import { Button, copyText } from './ui';

const INPUT =
    'w-full rounded-lg border border-line-strong bg-ink px-3 py-2 text-sm text-text outline-none focus:border-pulse';

/** Add a router, or edit the one given. */
export default function RouterForm({
    router,
    gateway,
    onClose,
    onSaved,
}: {
    router: NetworkRouter | null;
    gateway: Gateway | null | undefined;
    onClose: () => void;
    onSaved: () => void;
}) {
    const [generated] = useState(randomPassword);
    const [copied, setCopied] = useState(false);
    const form = useForm({
        name: router?.name ?? '',
        kind: router?.kind ?? gateway?.kind ?? ('openwrt' as RouterKind),
        address: router?.address ?? (gateway?.kind ? gateway.address : ''),
        username: router?.username ?? '',
        password: '',
        accept_invalid_certs: router?.accept_invalid_certs ?? false,
    });
    const { data, setData, errors, processing } = form;
    const snmp = data.kind === 'snmp';

    useEffect(() => {
        const close = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
        window.addEventListener('keydown', close);
        return () => window.removeEventListener('keydown', close);
    }, [onClose]);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onSaved };
        if (router) form.put(`/routers/${router.id}`, options);
        else form.post('/routers', options);
    };

    const copySetup = () => {
        copyText(setupCommands(data.kind, generated));
        setData((current) => ({ ...current, username: 'wirepulse', password: generated }));
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1500);
    };

    return (
        <div
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6 backdrop-blur-sm"
            onClick={onClose}
        >
            <div
                role="dialog"
                aria-modal="true"
                aria-label={router ? 'Edit router' : 'Add a router'}
                className="max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-2xl border border-pulse/30 bg-panel p-6 glow"
                onClick={(e) => e.stopPropagation()}
            >
                <div className="mb-1 flex items-center justify-between">
                    <h2 className="text-lg font-semibold">{router ? `Edit ${router.name}` : 'Add a router'}</h2>
                    <button onClick={onClose} className="text-muted hover:text-text" aria-label="Close">
                        ✕
                    </button>
                </div>
                <p className="mb-5 text-sm text-soft">
                    The hub signs in every few seconds and only reads. The password is stored encrypted on the hub.
                </p>

                {!router && <GatewayNotice gateway={gateway} />}

                <div className="mb-5 inline-flex rounded-lg border border-line p-0.5">
                    {(Object.keys(KIND_LABEL) as RouterKind[]).map((kind) => (
                        <button
                            key={kind}
                            onClick={() => setData('kind', kind)}
                            aria-pressed={data.kind === kind}
                            className={`rounded-md px-3 py-1 text-sm ${data.kind === kind ? 'bg-pulse/15 text-pulse' : 'text-soft hover:text-text'}`}
                        >
                            {KIND_LABEL[kind]}
                        </button>
                    ))}
                </div>

                {snmp ? (
                    <p className="mb-5 text-sm text-soft">
                        Works with most routers that offer SNMP v2c, such as OPNsense, pfSense, Ubiquiti and DD-WRT.
                        Turn SNMP on in the router's settings with a read-only community that isn't “public”, and allow
                        only this hub. SNMP v2c sends the community unencrypted.
                    </p>
                ) : (
                    <details className="mb-5 rounded-lg border border-line" open={!router}>
                        <summary className="cursor-pointer px-3 py-2 text-sm text-text">
                            Create a read-only user on the router (recommended)
                        </summary>
                        <div className="border-t border-line p-3">
                            <p className="mb-2 text-[13px] text-soft">
                                {data.kind === 'openwrt'
                                    ? 'Run this on the router over SSH. It needs LuCI, which most OpenWrt builds include. Copying it also fills in the form below.'
                                    : 'Run this in the RouterOS terminal (version 7.1 or newer). Copying it also fills in the form below.'}
                            </p>
                            <pre className="max-h-44 overflow-auto rounded-lg border border-line bg-ink p-3 font-mono text-[11.5px] text-soft">
                                {setupCommands(data.kind, generated)}
                            </pre>
                            <Button onClick={copySetup} className="mt-2">
                                {copied ? 'Copied' : 'Copy and fill in the form'}
                            </Button>
                        </div>
                    </details>
                )}

                <form onSubmit={submit} className="grid grid-cols-2 gap-4">
                    <Field label="Name" error={errors.name}>
                        <input
                            className={INPUT}
                            value={data.name}
                            onChange={(e) => setData('name', e.target.value)}
                            placeholder="Home router"
                        />
                    </Field>
                    <Field label="Address" error={errors.address}>
                        <input
                            className={INPUT}
                            value={data.address}
                            onChange={(e) => setData('address', e.target.value)}
                            placeholder={snmp ? '192.168.1.1' : 'https://192.168.1.1'}
                        />
                    </Field>
                    {!snmp && (
                        <Field label="Username" error={errors.username}>
                            <input
                                className={INPUT}
                                value={data.username}
                                onChange={(e) => setData('username', e.target.value)}
                                autoComplete="off"
                            />
                        </Field>
                    )}
                    <Field label={snmp ? 'Community' : 'Password'} error={errors.password}>
                        <input
                            className={INPUT}
                            type="password"
                            value={data.password}
                            onChange={(e) => setData('password', e.target.value)}
                            placeholder={router ? 'Leave blank to keep the saved one' : ''}
                            autoComplete="new-password"
                        />
                    </Field>
                    {!snmp && (
                        <div className="col-span-2 grid gap-2 text-[13px] text-soft">
                            <label className="flex items-center gap-2">
                                <input
                                    type="checkbox"
                                    checked={data.accept_invalid_certs}
                                    onChange={(e) => setData('accept_invalid_certs', e.target.checked)}
                                />
                                Accept a self-signed certificate
                            </label>
                            {data.address.trim() !== '' && !data.address.trim().startsWith('https://') && (
                                <p className="text-warn">
                                    Without https:// in the address, the password crosses your network unencrypted.
                                </p>
                            )}
                        </div>
                    )}
                    <div className="col-span-2 flex justify-end gap-2">
                        <Button onClick={onClose}>Cancel</Button>
                        <Button type="submit" variant="primary" disabled={processing}>
                            {processing ? 'Connecting…' : router ? 'Save' : 'Add router'}
                        </Button>
                    </div>
                </form>
            </div>
        </div>
    );
}

function GatewayNotice({ gateway }: { gateway: Gateway | null | undefined }) {
    if (!gateway) return null;
    if (gateway.kind) {
        return (
            <p className="mb-5 rounded-lg border border-pulse/40 bg-pulse/10 px-3 py-2 text-sm text-pulse">
                Found {KIND_LABEL[gateway.kind]} at {gateway.ip}, the router this hub is connected to.
            </p>
        );
    }
    return (
        <p className="mb-5 rounded-lg border border-warn/40 bg-warn/10 px-3 py-2 text-sm text-warn">
            This hub is connected to {gateway.ip}
            {gateway.server && ` (${gateway.server})`}, which doesn't offer OpenWrt or RouterOS access. If it supports
            SNMP you can try that. Most routers supplied by internet providers don't.
        </p>
    );
}

function Field({ label, error, children }: { label: string; error?: string; children: ReactNode }) {
    return (
        <label className="block">
            <span className="mb-1.5 block text-xs font-medium tracking-wide text-soft">{label}</span>
            {children}
            {error && <span className="mt-1 block text-xs text-danger">{error}</span>}
        </label>
    );
}
