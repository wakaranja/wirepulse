import { useEffect, useState } from 'react';

import { bytes, clock, endpoint, rate } from '../lib/format';
import { type Connection, isExposedHttp } from '../lib/live';
import { MethodBadge } from './Tables';
import { Badge, Button } from './ui';

interface Sample {
    connection_id: number;
    tx_packets: number;
    rx_packets: number;
    outbound_hex: string;
    inbound_hex: string;
    limit: number;
}

interface Props {
    deviceId: string;
    deviceName: string;
    connection: Connection;
    onClose: () => void;
}

/** Everything known about one connection, and the first bytes each side sent. */
export default function Inspector({ deviceId, deviceName, connection: initial, onClose }: Props) {
    const [connection, setConnection] = useState(initial);
    const [sample, setSample] = useState<Sample | null>(null);
    const [state, setState] = useState<'loading' | 'ready' | 'missing'>('loading');

    useEffect(() => {
        let active = true;
        setState('loading');
        fetch(`/devices/${encodeURIComponent(deviceId)}/connections/${initial.id}/sample`, {
            headers: { Accept: 'application/json' },
            credentials: 'same-origin',
        })
            .then((r) => r.json() as Promise<{ connection: Connection | null; sample: Sample | null }>)
            .then((data) => {
                if (!active) return;
                if (data.connection) setConnection(data.connection);
                setSample(data.sample);
                setState(data.sample ? 'ready' : 'missing');
            })
            .catch(() => active && setState('missing'));
        return () => {
            active = false;
        };
    }, [deviceId, initial.id]);

    useEffect(() => {
        const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
        window.addEventListener('keydown', onKey);
        return () => window.removeEventListener('keydown', onKey);
    }, [onClose]);

    const c = connection;
    const local = {
        title: deviceName,
        detail: endpoint(c.local_ip, c.local_port),
        extra: `${c.app}${c.pid ? ` · pid ${c.pid}` : ''}`,
    };
    const remote = {
        title: c.remote_host ?? c.remote_ip,
        detail: endpoint(c.remote_ip, c.remote_port),
        extra: c.remote_is_local ? 'on your network' : 'on the internet',
    };
    const [source, destination] = c.direction === 'outbound' ? [local, remote] : [remote, local];
    const exposed = isExposedHttp(c);

    return (
        <div
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
            onClick={onClose}
        >
            <div
                className="flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl border border-pulse/30 bg-panel glow"
                onClick={(e) => e.stopPropagation()}
            >
                <header className="flex items-center gap-3 border-b border-line px-5 py-3">
                    <h2 className="text-base font-semibold">Connection details</h2>
                    <Badge>{c.transport}</Badge>
                    {c.app_protocol && <Badge tone={exposed ? 'danger' : 'pulse'}>{c.app_protocol}</Badge>}
                    {c.http_method && <MethodBadge method={c.http_method} />}
                    {c.http_path && (
                        <span className="min-w-0 truncate font-mono text-xs text-soft" title={c.http_path}>
                            {c.http_path}
                        </span>
                    )}
                    <span className="font-mono text-xs text-muted">#{c.id}</span>
                    <button onClick={onClose} className="ml-auto text-muted hover:text-text" aria-label="Close">
                        ✕
                    </button>
                </header>

                <div className="min-h-0 flex-1 overflow-y-auto p-5">
                    {exposed && (
                        <p className="mb-4 rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">
                            This connection uses plain HTTP to a host on the internet. Anyone along the way can read and
                            change what is sent.
                        </p>
                    )}

                    <div className="grid grid-cols-[1fr_auto_1fr] items-stretch gap-3">
                        <Endpoint label="Source" {...source} />
                        <div className="flex flex-col items-center justify-center font-mono text-xs text-muted">
                            <span className="text-lg text-pulse">→</span>
                            {c.direction === 'outbound' ? 'opened by this device' : 'opened by the remote'}
                        </div>
                        <Endpoint label="Destination" {...destination} />
                    </div>

                    <dl className="mt-4 grid grid-cols-2 gap-x-6 gap-y-2 rounded-xl border border-line p-4 text-sm sm:grid-cols-4">
                        <Fact label="Download now" value={rate(c.traffic.rx_bps)} tone="text-pulse" />
                        <Fact label="Upload now" value={rate(c.traffic.tx_bps)} tone="text-upload" />
                        <Fact
                            label="Received"
                            value={`${bytes(c.traffic.rx_bytes)}${sample ? ` · ${sample.rx_packets} pkts` : ''}`}
                        />
                        <Fact
                            label="Sent"
                            value={`${bytes(c.traffic.tx_bytes)}${sample ? ` · ${sample.tx_packets} pkts` : ''}`}
                        />
                        <Fact label="Opened" value={clock(c.first_seen_ms)} />
                        <Fact label="Last packet" value={clock(c.last_seen_ms)} />
                        <Fact label="State" value={c.state?.toLowerCase() ?? '—'} />
                        <Fact label="Direction" value={c.direction} />
                    </dl>

                    <section className="mt-5">
                        <div className="mb-2 flex items-baseline gap-2">
                            <h3 className="text-sm font-semibold">Captured packet data (pcap)</h3>
                            <span className="text-xs text-muted">
                                the first {sample ? bytes(sample.limit) : '4 KB'} of payload in each direction, as the
                                agent captured it
                            </span>
                        </div>
                        {state === 'loading' && <Note>Asking the agent for its capture…</Note>}
                        {state === 'missing' && (
                            <Note>
                                No capture for this connection. It may have closed, or the agent runs without packet
                                capture (sockets-only mode).
                            </Note>
                        )}
                        {state === 'ready' && sample && (
                            <div className="grid gap-4">
                                <Payload
                                    title={`Sent by ${local.title} → ${remote.title}`}
                                    hex={sample.outbound_hex}
                                    connection={c}
                                    tone="upload"
                                />
                                <Payload
                                    title={`Received by ${local.title} ← ${remote.title}`}
                                    hex={sample.inbound_hex}
                                    connection={c}
                                    tone="pulse"
                                />
                            </div>
                        )}
                    </section>
                </div>

                <footer className="flex justify-end border-t border-line px-5 py-3">
                    <Button onClick={onClose}>Close</Button>
                </footer>
            </div>
        </div>
    );
}

function Endpoint({ label, title, detail, extra }: { label: string; title: string; detail: string; extra: string }) {
    return (
        <div className="min-w-0 rounded-xl border border-line bg-raised/50 p-4">
            <div className="mb-1 font-mono text-[10.5px] tracking-widest text-muted uppercase">{label}</div>
            <div className="truncate font-semibold" title={title}>
                {title}
            </div>
            <div className="truncate font-mono text-xs text-soft">{detail}</div>
            <div className="truncate text-xs text-muted">{extra}</div>
        </div>
    );
}

function Fact({ label, value, tone = 'text-text' }: { label: string; value: string; tone?: string }) {
    return (
        <div className="min-w-0">
            <dt className="font-mono text-[10.5px] tracking-wider text-muted uppercase">{label}</dt>
            <dd className={`truncate font-mono text-[13px] ${tone}`}>{value}</dd>
        </div>
    );
}

function Note({ children }: { children: React.ReactNode }) {
    return <p className="rounded-lg border border-line bg-raised/40 px-3 py-3 text-sm text-soft">{children}</p>;
}

function Payload({
    title,
    hex,
    connection,
    tone,
}: {
    title: string;
    hex: string;
    connection: Connection;
    tone: 'pulse' | 'upload';
}) {
    const [raw, setRaw] = useState(false);
    const data = fromHex(hex);
    const http = data.length ? parseHttp(data) : null;
    const border = tone === 'pulse' ? 'border-pulse/30' : 'border-upload/30';

    return (
        <div className={`overflow-hidden rounded-xl border ${border}`}>
            <div className="flex items-center gap-2 border-b border-line bg-raised/60 px-4 py-2">
                <span className={`size-2 rounded-full ${tone === 'pulse' ? 'bg-pulse' : 'bg-upload'}`} />
                <span className="truncate text-sm font-medium">{title}</span>
                <span className="ml-auto font-mono text-xs text-muted">{bytes(data.length)} captured</span>
                {data.length > 0 && (
                    <button onClick={() => setRaw((r) => !r)} className="font-mono text-xs text-soft hover:text-pulse">
                        {raw ? 'hide raw bytes' : 'raw bytes'}
                    </button>
                )}
            </div>

            <div className="p-4">
                {data.length === 0 && <p className="text-sm text-muted">Nothing sent in this direction yet.</p>}

                {data.length > 0 && http && (
                    <div className="grid gap-3">
                        <div>
                            <Label>{http.isRequest ? 'HTTP request' : 'HTTP response'}</Label>
                            <div className="flex items-center gap-2">
                                {http.method && <MethodBadge method={http.method} />}
                                <code className="min-w-0 font-mono text-[13px] break-all text-text">
                                    {http.method ? http.startLine.slice(http.method.length + 1) : http.startLine}
                                </code>
                            </div>
                        </div>
                        {http.query.length > 0 && <Pairs title="Query parameters (GET)" pairs={http.query} />}
                        {http.headers.length > 0 && (
                            <div>
                                <Label>Headers</Label>
                                <table className="w-full font-mono text-xs">
                                    <tbody>
                                        {http.headers.map(([name, value], i) => (
                                            <tr key={i} className="align-top">
                                                <td className="w-48 py-0.5 pr-3 text-muted">{name}</td>
                                                <td className="py-0.5 break-all text-soft">{value}</td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        )}
                        <Body http={http} />
                    </div>
                )}

                {data.length > 0 && !http && (
                    <div className="flex items-start gap-3 rounded-lg border border-line bg-raised/40 p-3">
                        <span className="text-lg">🔒</span>
                        <div className="text-sm">
                            <div className="font-medium">Scrambled data</div>
                            <div className="text-soft">
                                {describeScrambled(connection)} The bytes on the wire can't be read as a message.
                            </div>
                        </div>
                    </div>
                )}

                {raw && data.length > 0 && (
                    <div className="mt-3">
                        <Label>Raw bytes (hex and text)</Label>
                        <pre className="max-h-72 overflow-auto rounded-lg border border-line bg-ink p-3 font-mono text-[11px] leading-relaxed text-soft">
                            {hexDump(data.slice(0, 1024))}
                            {data.length > 1024 ? `\n… ${bytes(data.length - 1024)} more` : ''}
                        </pre>
                    </div>
                )}
            </div>
        </div>
    );
}

function Body({ http }: { http: Http }) {
    const truncated =
        http.contentLength !== null && http.contentLength > http.body.length
            ? `showing the first ${bytes(http.body.length)} of ${bytes(http.contentLength)}`
            : null;

    if (http.body.length === 0) {
        return (
            <div>
                <Label>Body</Label>
                <p className="text-sm text-muted">No body in the captured bytes.</p>
            </div>
        );
    }
    if (http.form) {
        return (
            <div>
                <Pairs title={`Form data (${http.form.kind})`} pairs={http.form.fields} />
                {truncated && <p className="mt-1 text-xs text-muted">Form {truncated}.</p>}
            </div>
        );
    }
    if (http.json !== null) {
        return (
            <div>
                <Label>JSON body</Label>
                <pre className="max-h-72 overflow-auto rounded-lg border border-line bg-ink p-3 font-mono text-xs whitespace-pre-wrap break-all text-text">
                    {http.json}
                </pre>
            </div>
        );
    }
    return (
        <div>
            <Label>{truncated ? `Body (${truncated})` : 'Body'}</Label>
            {http.bodyText !== null ? (
                <pre className="max-h-72 overflow-auto rounded-lg border border-line bg-ink p-3 font-mono text-xs whitespace-pre-wrap break-all text-text">
                    {http.bodyText}
                </pre>
            ) : (
                <p className="text-sm text-soft">
                    Binary or compressed body ({bytes(http.body.length)}
                    {http.encoding ? `, ${http.encoding}` : ''}). Use raw bytes to see it.
                </p>
            )}
        </div>
    );
}

function Pairs({ title, pairs }: { title: string; pairs: [string, string][] }) {
    return (
        <div>
            <Label>{title}</Label>
            <table className="w-full overflow-hidden rounded-lg border border-line font-mono text-xs">
                <tbody className="divide-y divide-line">
                    {pairs.map(([name, value], i) => (
                        <tr key={i} className="align-top">
                            <td className="w-48 bg-raised/50 px-3 py-1.5 break-all text-soft">{name}</td>
                            <td className="px-3 py-1.5 break-all text-text">
                                {value === '' ? <span className="text-muted">(empty)</span> : value}
                            </td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}

function Label({ children }: { children: string }) {
    return <div className="mb-1 font-mono text-[10.5px] tracking-widest text-muted uppercase">{children}</div>;
}

function describeScrambled(c: Connection): string {
    switch (c.app_protocol) {
        case 'tls':
            return 'This is HTTPS or another TLS connection: everything after the handshake is encrypted.';
        case 'quic':
            return 'This is QUIC (HTTP/3), which is always encrypted.';
        case 'ssh':
            return 'This is SSH, which is encrypted.';
        case 'dns':
            return 'This is DNS, a binary lookup protocol rather than a readable message.';
        default:
            return 'This is not plain HTTP: it is encrypted or a binary protocol.';
    }
}

function fromHex(hex: string): Uint8Array {
    const out = new Uint8Array(hex.length >> 1);
    for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.substr(i * 2, 2), 16);
    return out;
}

const METHODS = ['GET ', 'POST ', 'PUT ', 'HEAD ', 'DELETE ', 'PATCH ', 'OPTIONS ', 'CONNECT ', 'HTTP/1.'];

interface Http {
    isRequest: boolean;
    startLine: string;
    method: string | null;
    query: [string, string][];
    form: { kind: string; fields: [string, string][] } | null;
    json: string | null;
    contentLength: number | null;
    headers: [string, string][];
    body: Uint8Array;
    bodyText: string | null;
    encoding: string | null;
}

function parseHttp(data: Uint8Array): Http | null {
    const head = latin1(data.slice(0, 16));
    if (!METHODS.some((m) => head.startsWith(m))) return null;

    let split = -1;
    for (let i = 0; i + 3 < data.length; i++) {
        if (data[i] === 13 && data[i + 1] === 10 && data[i + 2] === 13 && data[i + 3] === 10) {
            split = i;
            break;
        }
    }
    const headerText = latin1(split >= 0 ? data.slice(0, split) : data);
    const body = split >= 0 ? data.slice(split + 4) : new Uint8Array();
    const [startLine, ...lines] = headerText.split('\r\n');
    const headers = lines
        .map((line) => {
            const at = line.indexOf(':');
            return at > 0 ? ([line.slice(0, at), line.slice(at + 1).trim()] as [string, string]) : null;
        })
        .filter((h): h is [string, string] => h !== null);
    const header = (name: string) => headers.find(([n]) => n.toLowerCase() === name)?.[1] ?? null;
    const encoding = header('content-encoding');
    const text = encoding && encoding !== 'identity' ? null : readableText(body);
    const isRequest = !head.startsWith('HTTP/');
    const parts = startLine.split(' ');
    const method = isRequest ? parts[0] : null;
    const target = isRequest ? (parts[1] ?? '') : '';
    const rawContentType = header('content-type') ?? '';
    const contentType = rawContentType.toLowerCase();
    const length = Number(header('content-length'));

    return {
        isRequest,
        startLine,
        method,
        query: queryPairs(target),
        form: text === null ? null : formData(rawContentType, text),
        json: text !== null && contentType.includes('json') ? prettyJson(text) : null,
        contentLength: Number.isFinite(length) && length > 0 ? length : null,
        headers,
        body,
        bodyText: text,
        encoding,
    };
}

function queryPairs(target: string): [string, string][] {
    const at = target.indexOf('?');
    if (at < 0) return [];
    return [...new URLSearchParams(target.slice(at + 1)).entries()];
}

/** Fields of a urlencoded or multipart form body. */
function formData(rawContentType: string, body: string): { kind: string; fields: [string, string][] } | null {
    const contentType = rawContentType.toLowerCase();
    if (contentType.includes('application/x-www-form-urlencoded')) {
        return { kind: 'urlencoded', fields: [...new URLSearchParams(body).entries()] };
    }
    // The boundary is case-sensitive, so read it from the header as sent...
    const boundary = /boundary="?([^";]+)"?/i.exec(rawContentType)?.[1];
    if (contentType.includes('multipart/form-data') && boundary) {
        const fields: [string, string][] = [];
        for (const part of body.split(`--${boundary}`)) {
            const split = part.indexOf('\r\n\r\n');
            if (split < 0) continue;
            const head = part.slice(0, split);
            const value = part.slice(split + 4).replace(/\r\n$/, '');
            const name = /name="([^"]*)"/.exec(head)?.[1];
            if (name === undefined) continue;
            const file = /filename="([^"]*)"/.exec(head)?.[1];
            fields.push([name, file !== undefined ? `file: ${file} (${value.length} bytes captured)` : value]);
        }
        return { kind: 'multipart', fields };
    }
    return null;
}

function prettyJson(text: string): string | null {
    try {
        return JSON.stringify(JSON.parse(text), null, 2);
    } catch {
        return null;
    }
}

function readableText(data: Uint8Array): string | null {
    if (!data.length) return '';
    const text = new TextDecoder('utf-8', { fatal: false }).decode(data);
    let control = 0;
    for (let i = 0; i < text.length; i++) {
        const code = text.charCodeAt(i);
        if ((code < 32 && code !== 9 && code !== 10 && code !== 13) || code === 0xfffd) control++;
    }
    return control / text.length > 0.05 ? null : text;
}

function latin1(data: Uint8Array): string {
    let out = '';
    for (const b of data) out += String.fromCharCode(b);
    return out;
}

function hexDump(data: Uint8Array): string {
    const rows: string[] = [];
    for (let i = 0; i < data.length; i += 16) {
        const chunk = data.slice(i, i + 16);
        const hex = [...chunk].map((b) => b.toString(16).padStart(2, '0')).join(' ');
        const text = [...chunk].map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : '.')).join('');
        rows.push(`${i.toString(16).padStart(4, '0')}  ${hex.padEnd(47)}  ${text}`);
    }
    return rows.join('\n');
}
