import { type Filter, emptyFilter, isFiltering } from '../lib/filter';

interface Props {
    filter: Filter;
    onChange: (filter: Filter) => void;
    showEvents: boolean;
    shown: number;
    total: number;
}

/** Search box and quick filters for the Connections and Log tables. */
export default function FilterBar({ filter, onChange, showEvents, shown, total }: Props) {
    const set = <K extends keyof Filter>(key: K, value: Filter[K]) => onChange({ ...filter, [key]: value });

    return (
        <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
            <div className="relative min-w-56 flex-1">
                <span className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-xs text-muted">
                    ⌕
                </span>
                <input
                    value={filter.text}
                    onChange={(e) => set('text', e.target.value)}
                    placeholder="Search app, host, IP, port, path…"
                    className="w-full rounded-lg border border-line bg-ink py-1.5 pr-2 pl-7 text-sm text-text outline-none placeholder:text-muted focus:border-pulse/60"
                />
            </div>
            <Select
                value={filter.protocol}
                onChange={(v) => set('protocol', v as Filter['protocol'])}
                options={[
                    ['all', 'All protocols'],
                    ['http', 'HTTP'],
                    ['tls', 'TLS / HTTPS'],
                    ['quic', 'QUIC'],
                    ['dns', 'DNS'],
                    ['other', 'Other'],
                ]}
            />
            <Select
                value={filter.method}
                onChange={(v) => set('method', v as Filter['method'])}
                options={[
                    ['all', 'Any method'],
                    ['GET', 'GET'],
                    ['POST', 'POST'],
                    ['other', 'Other methods'],
                ]}
            />
            <Select
                value={filter.direction}
                onChange={(v) => set('direction', v as Filter['direction'])}
                options={[
                    ['all', 'In and out'],
                    ['outbound', 'Outbound'],
                    ['inbound', 'Inbound'],
                ]}
            />
            {showEvents && (
                <Select
                    value={filter.event}
                    onChange={(v) => set('event', v as Filter['event'])}
                    options={[
                        ['all', 'Opened and closed'],
                        ['opened', 'Opened'],
                        ['closed', 'Closed'],
                    ]}
                />
            )}
            <label className="flex items-center gap-1.5 text-xs text-soft">
                <input
                    type="checkbox"
                    checked={filter.exposedOnly}
                    onChange={(e) => set('exposedOnly', e.target.checked)}
                    className="accent-[var(--color-danger)]"
                />
                Plain HTTP to internet
            </label>
            <span className="ml-auto font-mono text-[11px] text-muted">
                {isFiltering(filter) ? `${shown} of ${total}` : `${total}`}
            </span>
            {isFiltering(filter) && (
                <button
                    onClick={() => onChange(emptyFilter)}
                    className="font-mono text-[11px] text-soft hover:text-pulse"
                >
                    clear
                </button>
            )}
        </div>
    );
}

function Select({
    value,
    onChange,
    options,
}: {
    value: string;
    onChange: (value: string) => void;
    options: [string, string][];
}) {
    return (
        <select
            value={value}
            onChange={(e) => onChange(e.target.value)}
            className="rounded-lg border border-line bg-ink px-2 py-1.5 text-xs text-soft outline-none focus:border-pulse/60"
        >
            {options.map(([v, label]) => (
                <option key={v} value={v}>
                    {label}
                </option>
            ))}
        </select>
    );
}
