<script lang="ts">
  import type { Sample } from "../lib/store.svelte";
  import { speed } from "../lib/format";

  let { samples, tick, height = 160, span = 600 }: { samples: Sample[]; tick: number; height?: number; span?: number } = $props();

  let canvas: HTMLCanvasElement | undefined = $state();
  let wrap: HTMLDivElement | undefined = $state();
  let width = $state(400);
  let hover = $state<{ x: number; s: Sample } | null>(null);

  const DL = "#e8a33d";
  const UP = "#7fb3c4";

  function niceMax(v: number) {
    if (v <= 0) return 102400;
    const steps = [1, 2, 2.5, 5, 10];
    const p = Math.pow(10, Math.floor(Math.log10(v)));
    for (const s of steps) if (s * p >= v) return s * p;
    return 10 * p;
  }

  const view = $derived.by(() => {
    void tick;
    return samples.slice(-span);
  });

  $effect(() => {
    void tick;
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const w = width;
    const h = height;
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    const ctx = canvas.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const pad = { l: 4, r: 4, t: 10, b: 4 };
    const pw = w - pad.l - pad.r;
    const ph = h - pad.t - pad.b;
    const data = view;
    const max = niceMax(Math.max(1, ...data.map((s) => Math.max(s.dl, s.up))) * 1.1);

    // grade
    ctx.strokeStyle = "rgba(255,255,255,0.05)";
    ctx.lineWidth = 1;
    ctx.font = "10.5px 'IBM Plex Mono', monospace";
    ctx.fillStyle = "#66655f";
    for (let i = 0; i <= 3; i++) {
      const y = Math.round(pad.t + (ph * i) / 3) + 0.5;
      ctx.beginPath();
      ctx.moveTo(pad.l, y);
      ctx.lineTo(w - pad.r, y);
      ctx.stroke();
      if (i < 3) ctx.fillText(speed((max * (3 - i)) / 3), pad.l + 4, y + 12);
    }
    if (data.length < 2) return;

    const x = (i: number) => pad.l + (pw * (i + (span - data.length))) / (span - 1);
    const y = (v: number) => pad.t + ph - (ph * v) / max;

    const area = (key: "dl" | "up", color: string, fill: boolean) => {
      ctx.beginPath();
      data.forEach((s, i) => (i ? ctx.lineTo(x(i), y(s[key])) : ctx.moveTo(x(i), y(s[key]))));
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.6;
      ctx.lineJoin = "round";
      ctx.stroke();
      if (fill) {
        ctx.lineTo(x(data.length - 1), pad.t + ph);
        ctx.lineTo(x(0), pad.t + ph);
        ctx.closePath();
        const g = ctx.createLinearGradient(0, pad.t, 0, pad.t + ph);
        g.addColorStop(0, color + "40");
        g.addColorStop(1, color + "00");
        ctx.fillStyle = g;
        ctx.fill();
      }
    };
    area("up", UP, true);
    area("dl", DL, true);

    if (hover) {
      ctx.strokeStyle = "rgba(255,255,255,0.18)";
      ctx.beginPath();
      ctx.moveTo(Math.round(hover.x) + 0.5, pad.t);
      ctx.lineTo(Math.round(hover.x) + 0.5, pad.t + ph);
      ctx.stroke();
    }
  });

  $effect(() => {
    if (!wrap) return;
    const ro = new ResizeObserver(([e]) => (width = Math.max(100, Math.floor(e.contentRect.width))));
    ro.observe(wrap);
    return () => ro.disconnect();
  });

  function move(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const px = e.clientX - r.left;
    const data = view;
    if (data.length < 2) return;
    const idx = Math.round(((px - 4) / (width - 8)) * (span - 1)) - (span - data.length);
    const s = data[Math.max(0, Math.min(data.length - 1, idx))];
    if (s) hover = { x: px, s };
  }
</script>

<div class="chart" bind:this={wrap} style:height="{height}px">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <canvas bind:this={canvas} style:width="{width}px" style:height="{height}px" onmousemove={move} onmouseleave={() => (hover = null)}></canvas>
  {#if hover}
    <div class="tip num" style:left="{Math.min(hover.x + 10, width - 150)}px">
      <div class="t">{new Date(hover.s.t).toLocaleTimeString("pt-BR")}</div>
      <div style:color={DL}>↓ {speed(hover.s.dl)}</div>
      <div style:color={UP}>↑ {speed(hover.s.up)}</div>
    </div>
  {/if}
</div>

<style>
  .chart {
    position: relative;
    width: 100%;
  }
  canvas {
    display: block;
  }
  .tip {
    position: absolute;
    top: 8px;
    padding: 6px 9px;
    background: #22242a;
    border: 1px solid var(--line-2);
    border-radius: 6px;
    font-size: 11.5px;
    pointer-events: none;
    white-space: nowrap;
  }
  .t {
    color: var(--faint);
    margin-bottom: 2px;
  }
</style>
