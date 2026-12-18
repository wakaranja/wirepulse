import { useEffect, useRef } from 'react';

import { rate } from '../lib/format';
import type { Theme } from '../lib/theme';

export interface GraphNode {
    id: string;
    label: string;
    sub?: string;
    /** Bytes per second downloaded (see `rxTowardCenter` for which way it flows). */
    rx: number;
    tx: number;
    /** Has plaintext HTTP to the internet: the node is ringed red. */
    alert?: boolean;
    /** The part of `rx` / `tx` that is plaintext HTTP to the internet: drawn as red particles. */
    exposedRx?: number;
    exposedTx?: number;
    /** A third label line, e.g. "CPU 12% · RAM 48% · 66°C", coloured by `vitalsTone`. */
    vitals?: string;
    vitalsTone?: 'ok' | 'warn' | 'danger';
    /** Offline or idle: drawn grey. */
    muted?: boolean;
    /** Remote end on the local network or tailnet. */
    local?: boolean;
    kind: 'internet' | 'device' | 'app' | 'host' | 'connection' | 'other';
    clickable?: boolean;
}

interface Props {
    center: GraphNode;
    nodes: GraphNode[];
    /** True when downloaded data travels from the outer nodes into the center (center is an app). */
    rxTowardCenter: boolean;
    selected?: string | null;
    theme: Theme;
    onSelect?: (node: GraphNode) => void;
}

type Rgb = [number, number, number];

interface Palette {
    download: Rgb;
    upload: Rgb;
    danger: Rgb;
    muted: Rgb;
    local: Rgb;
    nodeFill: string;
    labelBacking: string;
    label: string;
    labelMuted: string;
    sub: string;
    subAlert: string;
    warn: string;
    trackAlpha: number;
}

interface Particle {
    t: number;
    speed: number;
    size: number;
    danger: boolean;
}

interface Lane {
    shown: number;
    exposed: number;
    particles: Particle[];
    debt: number;
}

interface NodeState {
    x: number;
    y: number;
    tx: number;
    ty: number;
    r: number;
    alpha: number;
    rx: Lane;
    up: Lane;
    node: GraphNode;
    gone: boolean;
}

/** Lane width in CSS pixels: thin for a trickle, wide for heavy traffic. */
function laneWidth(bps: number) {
    if (bps <= 0) return 0.8;
    return Math.min(16, 1.2 + 2.6 * Math.log10(1 + bps / 400));
}

/** Particles per second on a lane. */
function emission(bps: number) {
    if (bps < 1) return 0;
    return Math.min(28, 0.6 + 2.2 * Math.log2(1 + bps / 3000));
}

function newLane(): Lane {
    return { shown: 0, exposed: 0, particles: [], debt: 0 };
}

function rgba([r, g, b]: Rgb, a: number) {
    return `rgba(${r},${g},${b},${a})`;
}

/** Resolve a theme color to RGB through a probe element, whatever format the stylesheet wrote it in. */
function cssColor(name: string, fallback: Rgb): Rgb {
    const probe = document.createElement('span');
    probe.style.color = `var(${name})`;
    probe.style.display = 'none';
    document.body.appendChild(probe);
    const value = getComputedStyle(probe).color;
    probe.remove();
    const match = /rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/.exec(value);
    return match ? [Number(match[1]), Number(match[2]), Number(match[3])] : fallback;
}

function readPalette(theme: Theme): Palette {
    const light = theme === 'light';
    const text = cssColor('--color-text', [230, 242, 234]);
    const muted = cssColor('--color-muted', [107, 127, 115]);
    const panel = cssColor('--color-panel', [7, 10, 8]);
    const ink = cssColor('--color-ink', [0, 0, 0]);
    return {
        download: cssColor('--color-pulse', [0, 220, 130]),
        upload: cssColor('--color-upload', [255, 159, 28]),
        danger: cssColor('--color-danger', [255, 59, 92]),
        muted,
        local: cssColor('--color-pulse-dim', [0, 137, 79]),
        nodeFill: rgba(panel, 1),
        labelBacking: rgba(ink, light ? 0.85 : 0.72),
        label: rgba(text, 1),
        labelMuted: rgba(muted, 1),
        sub: rgba(muted, 1),
        subAlert: rgba(cssColor('--color-danger', [255, 59, 92]), 1),
        warn: rgba(cssColor('--color-warn', [255, 176, 32]), 1),
        trackAlpha: light ? 0.3 : 0.22,
    };
}

export default function FlowCanvas({ center, nodes, rxTowardCenter, selected, theme, onSelect }: Props) {
    const canvasRef = useRef<HTMLCanvasElement>(null);
    const props = useRef({ center, nodes, rxTowardCenter, selected, onSelect, theme });
    props.current = { center, nodes, rxTowardCenter, selected, onSelect, theme };
    // Read lazily on the next frame: the theme class on <html> changes after this component renders...
    const palette = useRef<Palette | null>(null);

    useEffect(() => {
        palette.current = null;
    }, [theme]);

    useEffect(() => {
        const canvas = canvasRef.current!;
        const ctx = canvas.getContext('2d')!;
        const states = new Map<string, NodeState>();
        let pulse = 0;
        let width = 0;
        let height = 0;
        let hover: string | null = null;
        let frame = 0;
        let last = performance.now();

        const resize = () => {
            const box = canvas.getBoundingClientRect();
            const dpr = window.devicePixelRatio || 1;
            width = box.width;
            height = box.height;
            canvas.width = Math.max(1, Math.round(width * dpr));
            canvas.height = Math.max(1, Math.round(height * dpr));
            ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        };
        const observer = new ResizeObserver(resize);
        observer.observe(canvas);
        resize();

        const layout = () => {
            const { nodes } = props.current;
            const cx = width / 2;
            const cy = height / 2;
            const ordered = [...nodes].sort((a, b) => a.id.localeCompare(b.id));
            const outer = ordered.length > 14 ? Math.ceil(ordered.length * 0.6) : ordered.length;
            const radiusX = Math.max(120, width / 2 - 110);
            const radiusY = Math.max(100, height / 2 - 70);

            const seen = new Set<string>();
            ordered.forEach((node, i) => {
                const ring = i < outer ? 0 : 1;
                const count = ring === 0 ? outer : ordered.length - outer;
                const index = ring === 0 ? i : i - outer;
                const angle = -Math.PI / 2 + (index / Math.max(1, count)) * Math.PI * 2 + (ring ? Math.PI / count : 0);
                const scale = ring === 0 ? 1 : 0.58;
                const x = cx + Math.cos(angle) * radiusX * scale;
                const y = cy + Math.sin(angle) * radiusY * scale;
                seen.add(node.id);

                let state = states.get(node.id);
                if (!state) {
                    state = {
                        x: cx,
                        y: cy,
                        tx: x,
                        ty: y,
                        r: 1,
                        alpha: 0,
                        rx: newLane(),
                        up: newLane(),
                        node,
                        gone: false,
                    };
                    states.set(node.id, state);
                }
                state.tx = x;
                state.ty = y;
                state.node = node;
                state.gone = false;
            });
            for (const [id, state] of states) {
                if (!seen.has(id)) state.gone = true;
            }
        };

        const curve = (s: NodeState, cx: number, cy: number, t: number, offset: number) => {
            const mx = (cx + s.x) / 2;
            const my = (cy + s.y) / 2;
            const dx = s.x - cx;
            const dy = s.y - cy;
            const len = Math.hypot(dx, dy) || 1;
            const nx = -dy / len;
            const ny = dx / len;
            const bend = len * 0.08;
            const qx = mx + nx * (bend + offset);
            const qy = my + ny * (bend + offset);
            const sx = cx + nx * offset;
            const sy = cy + ny * offset;
            const ex = s.x + nx * offset;
            const ey = s.y + ny * offset;
            const u = 1 - t;
            return {
                x: u * u * sx + 2 * u * t * qx + t * t * ex,
                y: u * u * sy + 2 * u * t * qy + t * t * ey,
                sx,
                sy,
                qx,
                qy,
                ex,
                ey,
            };
        };

        const stepLane = (lane: Lane, target: number, exposed: number, dt: number) => {
            lane.shown += (target - lane.shown) * Math.min(1, dt * 4);
            lane.exposed = target > 0 ? Math.min(1, exposed / target) : 0;
            lane.debt += emission(lane.shown) * dt;
            while (lane.debt >= 1) {
                lane.debt -= 1;
                if (lane.particles.length < 60) {
                    const share = lane.exposed > 0 ? Math.max(0.15, lane.exposed) : 0;
                    lane.particles.push({
                        t: 0,
                        speed: 0.28 + Math.random() * 0.18,
                        size: 0.8 + Math.random() * 0.6,
                        danger: Math.random() < share,
                    });
                }
            }
            for (const p of lane.particles) p.t += p.speed * dt;
            lane.particles = lane.particles.filter((p) => p.t < 1);
        };

        const drawLane = (
            s: NodeState,
            lane: Lane,
            cx: number,
            cy: number,
            offset: number,
            color: Rgb,
            inward: boolean,
            pal: Palette,
        ) => {
            const w = laneWidth(lane.shown);
            const c = curve(s, cx, cy, 0, offset);
            ctx.beginPath();
            ctx.moveTo(c.sx, c.sy);
            ctx.quadraticCurveTo(c.qx, c.qy, c.ex, c.ey);
            const base = lane.exposed > 0.5 ? pal.danger : color;
            ctx.strokeStyle = rgba(base, (lane.shown > 0 ? pal.trackAlpha : 0.08) * s.alpha);
            ctx.lineWidth = w;
            ctx.lineCap = 'round';
            ctx.stroke();

            ctx.shadowBlur = 10;
            for (const p of lane.particles) {
                const tint = p.danger ? pal.danger : color;
                ctx.shadowColor = rgba(tint, 0.9);
                ctx.fillStyle = rgba(tint, 0.95 * s.alpha);
                const point = curve(s, cx, cy, inward ? 1 - p.t : p.t, offset);
                ctx.beginPath();
                ctx.arc(point.x, point.y, Math.max(1.4, w * 0.42) * p.size, 0, Math.PI * 2);
                ctx.fill();
            }
            ctx.shadowBlur = 0;
        };

        const drawNode = (
            x: number,
            y: number,
            radius: number,
            node: GraphNode,
            alpha: number,
            highlighted: boolean,
            pal: Palette,
        ) => {
            const r = Math.max(1, radius);
            const color = node.alert ? pal.danger : node.muted ? pal.muted : node.local ? pal.local : pal.download;
            ctx.globalAlpha = Math.max(0, Math.min(1, alpha));

            const halo = ctx.createRadialGradient(x, y, r * 0.6, x, y, r * 2.1);
            halo.addColorStop(0, rgba(color, node.muted ? 0.05 : highlighted ? 0.35 : 0.2));
            halo.addColorStop(1, rgba(color, 0));
            ctx.fillStyle = halo;
            ctx.beginPath();
            ctx.arc(x, y, r * 2.1, 0, Math.PI * 2);
            ctx.fill();

            ctx.beginPath();
            ctx.arc(x, y, r, 0, Math.PI * 2);
            ctx.fillStyle = pal.nodeFill;
            ctx.fill();
            ctx.lineWidth = highlighted ? 3 : 1.4;
            ctx.strokeStyle = rgba(color, highlighted ? 1 : 0.8);
            ctx.stroke();
            if (highlighted) {
                ctx.beginPath();
                ctx.arc(x, y, r + 6, 0, Math.PI * 2);
                ctx.setLineDash([3, 4]);
                ctx.lineWidth = 1.2;
                ctx.stroke();
                ctx.setLineDash([]);
            }

            drawGlyph(x, y, r, node, color);

            ctx.textAlign = 'center';
            ctx.textBaseline = 'top';
            const title = truncate(node.label, 26);
            const sub = truncate(node.sub ?? (node.rx || node.tx ? `↓${rate(node.rx)} ↑${rate(node.tx)}` : ''), 32);
            ctx.font = '600 12px "Public Sans", system-ui, sans-serif';
            const titleWidth = ctx.measureText(title).width;
            ctx.font = '500 10.5px "JetBrains Mono", ui-monospace, monospace';
            const subWidth = sub ? ctx.measureText(sub).width : 0;
            const vitals = node.vitals ? truncate(node.vitals, 40) : '';
            const vitalsWidth = vitals ? ctx.measureText(vitals).width : 0;
            const backing = Math.max(titleWidth, subWidth, vitalsWidth) + 12;
            ctx.fillStyle = pal.labelBacking;
            ctx.beginPath();
            ctx.roundRect(x - backing / 2, y + r + 5, backing, (sub ? 34 : 20) + (vitals ? 14 : 0), 5);
            ctx.fill();

            ctx.font = '600 12px "Public Sans", system-ui, sans-serif';
            ctx.fillStyle = node.muted ? pal.labelMuted : pal.label;
            ctx.fillText(title, x, y + r + 8);
            ctx.font = '500 10.5px "JetBrains Mono", ui-monospace, monospace';
            ctx.fillStyle = node.alert ? pal.subAlert : pal.sub;
            if (sub) ctx.fillText(sub, x, y + r + 24);
            if (vitals) {
                ctx.fillStyle =
                    node.vitalsTone === 'danger' ? pal.subAlert : node.vitalsTone === 'warn' ? pal.warn : pal.sub;
                ctx.fillText(vitals, x, y + r + (sub ? 38 : 24));
            }
            ctx.globalAlpha = 1;
        };

        const drawGlyph = (x: number, y: number, r: number, node: GraphNode, color: Rgb) => {
            ctx.strokeStyle = rgba(color, 0.9);
            ctx.fillStyle = rgba(color, 0.9);
            ctx.lineWidth = 1.4;
            const g = r * 0.5;
            if (node.kind === 'internet') {
                ctx.beginPath();
                ctx.arc(x, y, g, 0, Math.PI * 2);
                ctx.moveTo(x - g, y);
                ctx.lineTo(x + g, y);
                ctx.ellipse(x, y, g * 0.45, g, 0, 0, Math.PI * 2);
                ctx.stroke();
                return;
            }
            if (node.kind === 'device') {
                ctx.strokeRect(x - g, y - g * 0.7, g * 2, g * 1.25);
                ctx.beginPath();
                ctx.moveTo(x - g * 0.45, y + g * 0.85);
                ctx.lineTo(x + g * 0.45, y + g * 0.85);
                ctx.stroke();
                return;
            }
            if (node.kind === 'connection') {
                ctx.beginPath();
                ctx.moveTo(x - g * 0.8, y - g * 0.3);
                ctx.lineTo(x + g * 0.8, y - g * 0.3);
                ctx.lineTo(x + g * 0.4, y - g * 0.7);
                ctx.moveTo(x + g * 0.8, y + g * 0.3);
                ctx.lineTo(x - g * 0.8, y + g * 0.3);
                ctx.lineTo(x - g * 0.4, y + g * 0.7);
                ctx.stroke();
                return;
            }
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.font = `600 ${Math.round(r * 0.72)}px "JetBrains Mono", ui-monospace, monospace`;
            ctx.fillText(initials(node.label), x, y + 1);
        };

        const draw = (now: number) => {
            const dt = Math.max(0, Math.min(0.05, (now - last) / 1000));
            last = Math.max(last, now);
            palette.current ??= readPalette(props.current.theme);
            const pal = palette.current;
            layout();
            const { center, rxTowardCenter, selected } = props.current;
            const cx = width / 2;
            const cy = height / 2;

            ctx.clearRect(0, 0, width, height);

            for (const [id, s] of states) {
                const ease = Math.min(1, dt * 5);
                s.x += (s.tx - s.x) * ease;
                s.y += (s.ty - s.y) * ease;
                s.alpha += ((s.gone ? 0 : 1) - s.alpha) * ease;
                const total = s.node.rx + s.node.tx;
                const targetR = s.node.kind === 'other' ? 13 : 15 + Math.min(14, 2.6 * Math.log10(1 + total / 800));
                s.r += (targetR - s.r) * ease;
                stepLane(s.rx, s.gone ? 0 : s.node.rx, s.node.exposedRx ?? 0, dt);
                stepLane(s.up, s.gone ? 0 : s.node.tx, s.node.exposedTx ?? 0, dt);
                if (s.gone && s.alpha < 0.02) states.delete(id);
            }

            for (const s of states.values()) {
                const down = s.node.muted ? pal.muted : pal.download;
                const up = s.node.muted ? pal.muted : pal.upload;
                const spacing = Math.max(laneWidth(s.rx.shown), laneWidth(s.up.shown)) / 2 + 2;
                drawLane(s, s.rx, cx, cy, -spacing, down, rxTowardCenter, pal);
                drawLane(s, s.up, cx, cy, spacing, up, !rxTowardCenter, pal);
            }

            for (const [id, s] of states) {
                drawNode(s.x, s.y, s.r, s.node, s.alpha, id === hover || id === selected, pal);
            }

            pulse = (pulse + dt * 0.6) % 1;
            ctx.beginPath();
            ctx.arc(cx, cy, 34 + pulse * 26, 0, Math.PI * 2);
            ctx.strokeStyle = rgba(center.alert ? pal.danger : pal.download, 0.35 * (1 - pulse));
            ctx.lineWidth = 1.5;
            ctx.stroke();
            drawNode(cx, cy, 34, center, 1, false, pal);
        };

        // One bad frame must never stop the animation for good...
        const render = (now: number) => {
            try {
                draw(now);
            } catch (error) {
                console.error('WirePulse: frame failed', error);
            }
            frame = requestAnimationFrame(render);
        };
        frame = requestAnimationFrame(render);

        const pick = (event: MouseEvent) => {
            const box = canvas.getBoundingClientRect();
            const x = event.clientX - box.left;
            const y = event.clientY - box.top;
            for (const [id, s] of states) {
                if (!s.gone && Math.hypot(s.x - x, s.y - y) <= Math.max(s.r, 16) + 4) return { id, s };
            }
            return null;
        };
        const onMove = (event: MouseEvent) => {
            const hit = pick(event);
            hover = hit?.id ?? null;
            canvas.style.cursor = hit && hit.s.node.clickable !== false ? 'pointer' : 'default';
        };
        const onClick = (event: MouseEvent) => {
            const hit = pick(event);
            if (hit && hit.s.node.clickable !== false) props.current.onSelect?.(hit.s.node);
        };
        canvas.addEventListener('mousemove', onMove);
        canvas.addEventListener('click', onClick);

        return () => {
            cancelAnimationFrame(frame);
            observer.disconnect();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('click', onClick);
        };
    }, []);

    return <canvas ref={canvasRef} className="block h-full w-full" />;
}

function truncate(text: string, max: number) {
    return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

function initials(label: string) {
    const clean = label
        .replace(/^www\./, '')
        .replace(/[^a-zA-Z0-9]/g, ' ')
        .trim();
    return (clean[0] ?? '?').toUpperCase();
}
