<script lang="ts" module>
  const P: Record<string, string> = {
    down: "M12 5v14M18 13l-6 6-6-6",
    up: "M12 19V5M6 11l6-6 6 6",
    plus: "M12 5v14M5 12h14",
    search: "M17 11a6 6 0 1 1-12 0 6 6 0 0 1 12 0zM20 20l-4.2-4.2",
    play: "M8 5.5v13l10.5-6.5z",
    pause: "M9 5v14M15 5v14",
    trash: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3",
    folder: "M3 7.5A1.5 1.5 0 0 1 4.5 6H9l2 2h8.5A1.5 1.5 0 0 1 21 9.5v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z",
    list: "M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01",
    chart: "M4 4v16h16M8 15l3.5-4 3 2.5L19 8",
    sliders: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
    tag: "M3.5 12.5V4.5a1 1 0 0 1 1-1h8l8 8-9 9zM8 8h.01",
    x: "M6 6l12 12M18 6L6 18",
    check: "M5 12.5l4.5 4.5L19 7.5",
    chevron: "M6 9l6 6 6-6",
    chevronRight: "M9 6l6 6-6 6",
    magnet: "M6 4h4v7a2 2 0 0 0 4 0V4h4v7a6 6 0 0 1-12 0zM6 8h4M14 8h4",
    file: "M13.5 3H6.5a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1V8zM13.5 3v5h5",
    screen: "M3.5 5h17v11.5h-17zM9 20h6M10.5 8.5v4.5l4-2.25z",
    gauge: "M12 14.5l3.5-4M4.5 18a8.5 8.5 0 1 1 15 0",
    refresh: "M19.5 10.5A7.5 7.5 0 0 0 5.6 7.5M4.5 4v4h4M4.5 13.5a7.5 7.5 0 0 0 13.9 3M19.5 20v-4h-4",
    alert: "M12 9v4M12 16.5h.01M10.3 4.4L3 17.5A2 2 0 0 0 4.7 20.5h14.6a2 2 0 0 0 1.7-3L13.7 4.4a2 2 0 0 0-3.4 0z",
    wand: "M4 20L15 9M17 3v3M15.5 4.5h3M20 8v2M19 9h2M13 4v1.5M12.25 4.75h1.5",
    layers: "M12 3.5l8.5 4.5-8.5 4.5L3.5 8zM3.5 12.5l8.5 4.5 8.5-4.5",
    power: "M12 3.5v8M6.6 6.6a7.5 7.5 0 1 0 10.8 0",
    sort: "M4 6h10M4 12h7M4 18h4M17.5 5v14M14.5 16l3 3 3-3",
    link: "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1",
    more: "M6 12h.01M12 12h.01M18 12h.01",
    bolt: "M13 3L5 13.5h6L10 21l8-10.5h-6z",
    clock: "M20.5 12a8.5 8.5 0 1 1-17 0 8.5 8.5 0 0 1 17 0zM12 7.5V12l3 2",
    disk: "M4 15.5h16M4 15.5L6.5 5h11L20 15.5v3a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM16.5 17.5h.01",
    globe: "M20.5 12a8.5 8.5 0 1 1-17 0 8.5 8.5 0 0 1 17 0zM3.5 12h17M12 3.5c2.5 2.6 3.5 5.3 3.5 8.5s-1 5.9-3.5 8.5c-2.5-2.6-3.5-5.3-3.5-8.5s1-5.9 3.5-8.5z",
    users: "M16 19.5v-1a3.5 3.5 0 0 0-3.5-3.5h-5A3.5 3.5 0 0 0 4 18.5v1M13.5 7.5a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0zM20 19.5v-1a3.5 3.5 0 0 0-2.5-3.35M15.5 4.15a3.5 3.5 0 0 1 0 6.7",
    info: "M20.5 12a8.5 8.5 0 1 1-17 0 8.5 8.5 0 0 1 17 0zM12 11v5M12 8h.01",
    arrowRight: "M5 12h14M13 6l6 6-6 6",
    arrowLeft: "M19 12H5M11 18l-6-6 6-6",
    volume: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
    volumeLow: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6",
    volumeX: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5",
    maximize: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
    minimize: "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5",
    cc: "M3.5 5.5h17v13h-17zM10.5 10.2a2.2 2.2 0 1 0 0 3.6M16.5 10.2a2.2 2.2 0 1 0 0 3.6",
    back10: "M4.5 12a7.5 7.5 0 1 0 2.4-5.5M4.5 4v4h4",
    fwd10: "M19.5 12a7.5 7.5 0 1 1-2.4-5.5M19.5 4v4h-4",
    next: "M6 5.5l9 6.5-9 6.5zM18 5v14",
    prev: "M18 5.5l-9 6.5 9 6.5zM6 5v14",
    glow: "M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0zM12 3v2M12 19v2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M3 12h2M19 12h2M5.6 18.4L7 17M17 7l1.4-1.4",
    gear: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 13.5l1.6 1.2-1.8 3.1-1.9-.7a7.4 7.4 0 0 1-2.1 1.2l-.3 2h-3.6l-.3-2a7.4 7.4 0 0 1-2.1-1.2l-1.9.7-1.8-3.1 1.6-1.2a7.6 7.6 0 0 1 0-3L3 9.3l1.8-3.1 1.9.7a7.4 7.4 0 0 1 2.1-1.2l.3-2h3.6l.3 2a7.4 7.4 0 0 1 2.1 1.2l1.9-.7L21 9.3l-1.6 1.2a7.6 7.6 0 0 1 0 3z",
  };
</script>

<script lang="ts">
  let { name, size = 16, stroke = 1.7, fill = false }: { name: string; size?: number; stroke?: number; fill?: boolean } =
    $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={fill ? "currentColor" : "none"}
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  style="flex:none"><path d={P[name] ?? ""} /></svg
>
