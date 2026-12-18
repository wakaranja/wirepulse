import { useState } from 'react';

import { Button, copyText } from './ui';

export interface Downloads {
    windows: boolean;
    linux: boolean;
}

export interface InstallCommands {
    windows_install: string;
    windows_uninstall: string;
    linux_install: string;
    linux_uninstall: string;
    valid_hours: number;
}

interface Props {
    agentKey: string;
    downloads: Downloads;
    install: InstallCommands;
    onClose: () => void;
}

type Platform = 'windows' | 'linux' | 'macos';

function detectPlatform(): Platform {
    if (typeof navigator === 'undefined') return 'windows';
    const agent = navigator.userAgent;
    if (/Windows/i.test(agent)) return 'windows';
    if (/Mac OS X|Macintosh/i.test(agent)) return 'macos';
    return 'linux';
}

export default function AddDevice({ agentKey, downloads, install, onClose }: Props) {
    const [platform, setPlatform] = useState<Platform>(detectPlatform);
    const hub = typeof window === 'undefined' ? '' : window.location.origin;
    const isLoopback = typeof window !== 'undefined' && /^(localhost|127\.|\[::1\])/.test(window.location.hostname);
    const fromCmd = `powershell -NoProfile -ExecutionPolicy Bypass -Command "${install.windows_install}"`;

    return (
        <div
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6 backdrop-blur-sm"
            onClick={onClose}
        >
            <div
                className="max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-2xl border border-pulse/30 bg-panel p-6 glow"
                onClick={(e) => e.stopPropagation()}
            >
                <div className="mb-1 flex items-center justify-between">
                    <h2 className="text-lg font-semibold">Add a device</h2>
                    <button onClick={onClose} className="text-muted hover:text-text" aria-label="Close">
                        ✕
                    </button>
                </div>
                <p className="mb-5 text-sm text-soft">
                    Open this page on the computer you want to watch, then run one command. It downloads the agent from
                    this hub and sets it up with this hub's address and key, so it reports every second and starts with
                    the computer.
                </p>

                {isLoopback && (
                    <p className="mb-5 rounded-lg border border-warn/40 bg-warn/10 px-3 py-2 text-sm text-warn">
                        You opened the dashboard as {window.location.hostname}, which other computers can't reach. Open
                        it by this machine's network address (its LAN IP, hostname or Tailscale name) so the commands
                        carry an address that works.
                    </p>
                )}

                <div className="mb-5 inline-flex rounded-lg border border-line p-0.5">
                    {(['windows', 'linux', 'macos'] as Platform[]).map((p) => (
                        <button
                            key={p}
                            onClick={() => setPlatform(p)}
                            className={`rounded-md px-3 py-1 text-sm ${platform === p ? 'bg-pulse/15 text-pulse' : 'text-soft hover:text-text'}`}
                        >
                            {p === 'macos' ? 'macOS' : p === 'linux' ? 'Linux' : 'Windows'}
                        </button>
                    ))}
                </div>

                {platform === 'windows' &&
                    (downloads.windows ? (
                        <div className="grid gap-4 text-sm text-soft">
                            <Section
                                title="Install"
                                hint="Open PowerShell as Administrator (right-click Start → Terminal (Admin)) and run:"
                            >
                                <Copyable text={install.windows_install} />
                            </Section>
                            <Section title="Or from Command Prompt" hint="In a Command Prompt opened as Administrator:">
                                <Copyable text={fromCmd} />
                            </Section>
                            <Section title="Remove" hint="In PowerShell as Administrator:">
                                <Copyable text={install.windows_uninstall} />
                            </Section>
                            <p className="text-xs text-muted">
                                The install link works for {install.valid_hours} hours; reopen this panel for a fresh
                                one. If Npcap is missing, the installer opens its download page: install it with the
                                default options so the agent can count bytes.
                            </p>
                        </div>
                    ) : (
                        <NotBuilt what="Windows agent" how="agent/scripts/build-windows.sh" />
                    ))}

                {platform === 'linux' &&
                    (downloads.linux ? (
                        <div className="grid gap-4 text-sm text-soft">
                            <Section title="Install" hint="In a terminal (x86_64, systemd):">
                                <Copyable text={install.linux_install} />
                            </Section>
                            <Section title="Remove">
                                <Copyable text={install.linux_uninstall} />
                            </Section>
                            <p className="text-xs text-muted">
                                The install link works for {install.valid_hours} hours. The installer adds libpcap if
                                it's missing and runs the agent as a systemd service with capture rights.
                            </p>
                        </div>
                    ) : (
                        <NotBuilt what="Linux agent" how="cd agent && cargo build --release" />
                    ))}

                {platform === 'macos' && (
                    <div className="grid gap-4 text-sm text-soft">
                        <p>
                            There's no prebuilt macOS agent on this hub yet. Build it on the Mac with{' '}
                            <span className="font-mono text-text">cd agent && cargo build --release</span>, then start
                            it:
                        </p>
                        <Copyable
                            text={`sudo ./wirepulse-agent --server ${hub} --key ${agentKey} --name "$(scutil --get ComputerName)"`}
                        />
                        <p className="text-xs text-muted">
                            To start it with the Mac, use the launchd plist in agent/packaging.
                        </p>
                    </div>
                )}
            </div>
        </div>
    );
}

function Section({ title, hint, children }: { title: string; hint?: string; children: React.ReactNode }) {
    return (
        <div className="grid gap-1.5">
            <div className="text-sm font-medium text-text">{title}</div>
            {hint && <div className="text-xs text-muted">{hint}</div>}
            {children}
        </div>
    );
}

function NotBuilt({ what, how }: { what: string; how: string }) {
    return (
        <p className="text-sm text-soft">
            This hub has no {what} to hand out yet. Build it with <span className="font-mono text-text">{how}</span>,
            then rebuild the hub release with <span className="font-mono text-text">hub/scripts/dist.sh</span>.
        </p>
    );
}

function Copyable({ text }: { text: string }) {
    const [copied, setCopied] = useState(false);
    return (
        <div className="flex items-center gap-2 rounded-lg border border-line bg-ink p-3">
            <code className="flex-1 font-mono text-[12px] leading-relaxed break-all text-pulse">{text}</code>
            <Button
                onClick={() => {
                    copyText(text);
                    setCopied(true);
                    window.setTimeout(() => setCopied(false), 1500);
                }}
            >
                {copied ? 'Copied' : 'Copy'}
            </Button>
        </div>
    );
}
