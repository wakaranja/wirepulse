import { useCallback, useEffect, useState } from 'react';

export type RouterKind = 'openwrt' | 'routeros' | 'snmp';

export const KIND_LABEL: Record<RouterKind, string> = {
    openwrt: 'OpenWrt',
    routeros: 'MikroTik RouterOS',
    snmp: 'Other (SNMP)',
};

export interface NetworkRouter {
    id: number;
    name: string;
    kind: RouterKind;
    address: string;
    username: string | null;
    accept_invalid_certs: boolean;
}

export interface RouterInterface {
    name: string;
    up: boolean;
    mac: string | null;
    addresses: string[];
    speed_mbps: number | null;
    wireless: boolean;
    is_wan: boolean;
    rx_bytes: number;
    tx_bytes: number;
    rx_bps: number;
    tx_bps: number;
}

export interface RouterClient {
    mac: string;
    ip: string | null;
    hostname: string | null;
    interface: string | null;
    online: boolean | null;
    dhcp: boolean;
    lease_secs: number | null;
    signal_dbm: number | null;
    rx_rate: number | null;
    tx_rate: number | null;
}

export interface Reading {
    system: {
        hostname: string;
        model: string;
        os: string;
        uptime_secs: number | null;
        cpu_percent: number | null;
        load_average: [number, number, number] | null;
        memory_total: number | null;
        memory_used: number | null;
        celsius: number | null;
        connections: number | null;
        connections_max: number | null;
    };
    wans: {
        name: string;
        device: string;
        up: boolean;
        proto: string | null;
        addresses: string[];
        gateway: string | null;
        dns: string[];
        uptime_secs: number | null;
    }[];
    interfaces: RouterInterface[];
    wifi: {
        device: string;
        ssid: string | null;
        channel: number | null;
        frequency_mhz: number | null;
        clients: number;
    }[];
    clients: RouterClient[];
    notes: string[];
}

export interface RouterEntry {
    router: NetworkRouter;
    state: {
        read_ms: number | null;
        tried_ms: number | null;
        error: string | null;
        reading: Reading | null;
        history: { ts_ms: number; rx_bps: number; tx_bps: number }[];
    };
    /** WirePulse device names by client MAC, for clients that run an agent. */
    agents: Record<string, string>;
}

export interface Gateway {
    ip: string;
    address: string;
    kind: RouterKind | null;
    server: string | null;
}

interface RouterData {
    now_ms: number;
    routers: RouterEntry[];
}

const REFRESH_MS = 5_000;

async function getJson<T>(url: string): Promise<T> {
    const response = await fetch(url, { headers: { Accept: 'application/json' }, credentials: 'same-origin' });
    if (!response.ok) throw new Error(`${response.status}`);
    return response.json() as Promise<T>;
}

/** Every router's latest reading, refreshed as often as the hub polls. */
export function useRouters(): { data: RouterData | null; failed: boolean; refresh: () => void } {
    const [data, setData] = useState<RouterData | null>(null);
    const [failed, setFailed] = useState(false);

    const refresh = useCallback(() => {
        getJson<RouterData>('/routers/data')
            .then((json) => {
                setData(json);
                setFailed(false);
            })
            .catch(() => setFailed(true));
    }, []);

    useEffect(() => {
        refresh();
        const timer = window.setInterval(refresh, REFRESH_MS);
        return () => window.clearInterval(timer);
    }, [refresh]);

    return { data, failed, refresh };
}

/** The hub's default gateway: undefined while looking, null when there is none to show. */
export function useGateway(): Gateway | null | undefined {
    const [gateway, setGateway] = useState<Gateway | null>();
    useEffect(() => {
        getJson<{ gateway: Gateway | null }>('/routers/gateway')
            .then((json) => setGateway(json.gateway))
            .catch(() => setGateway(null));
    }, []);
    return gateway;
}

/** A password for the read-only user. Works on plain HTTP, where crypto.randomUUID is missing. */
export function randomPassword(): string {
    const letters = 'abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789';
    return Array.from(crypto.getRandomValues(new Uint32Array(20)), (n) => letters[n % letters.length]).join('');
}

const OPENWRT_ACL = `{
  "wirepulse": {
    "description": "Read-only access for WirePulse",
    "read": {
      "ubus": {
        "system": ["board", "info"],
        "network.interface": ["dump"],
        "luci-rpc": ["getNetworkDevices", "getDHCPLeases", "getHostHints"],
        "iwinfo": ["info", "assoclist"],
        "file": ["read"]
      },
      "file": {
        "/proc/stat": ["read"],
        "/proc/net/arp": ["read"],
        "/proc/sys/net/netfilter/nf_conntrack_count": ["read"],
        "/proc/sys/net/netfilter/nf_conntrack_max": ["read"],
        "/sys/class/thermal/thermal_zone0/temp": ["read"]
      }
    }
  }
}`;

/** Commands that create a user which can read status and change nothing. */
export function setupCommands(kind: RouterKind, password: string): string {
    if (kind === 'openwrt') {
        return `cat > /usr/share/rpcd/acl.d/wirepulse.json <<'EOF'
${OPENWRT_ACL}
EOF
uci set rpcd.wirepulse=login
uci set rpcd.wirepulse.username='wirepulse'
uci set rpcd.wirepulse.password="$(uhttpd -m '${password}')"
uci -q delete rpcd.wirepulse.read
uci add_list rpcd.wirepulse.read='wirepulse'
uci commit rpcd
/etc/init.d/rpcd restart`;
    }
    return `/user/group/add name=wirepulse policy=read,rest-api
/user/add name=wirepulse group=wirepulse password="${password}"`;
}
