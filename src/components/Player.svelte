<script lang="ts">
  import { onMount, onDestroy, untrack } from "svelte";
  import JASSUB from "jassub";
  import { store, type PlayerSession } from "../lib/store.svelte";
  import { qbt, isTauri, type TorrentFile } from "../lib/api";
  import { media, unsupportedReason, langName, type Probe, type SubTrack } from "../lib/media";
  import { watch, closePlayer, openCurrentInMpv } from "../lib/watch";
  import Icon from "./Icon.svelte";

  let { session }: { session: PlayerSession } = $props();
  // a sessão não muda enquanto o componente existe ({#key} no App recria ao trocar de episódio)
  const s = untrack(() => session);

  let video: HTMLVideoElement | undefined = $state();
  let stage: HTMLDivElement | undefined = $state();
  let ambA: HTMLCanvasElement | undefined = $state();
  let ambB: HTMLCanvasElement | undefined = $state();

  let playing = $state(false);
  let current = $state(0);
  let duration = $state(0);
  let buffered = $state<[number, number][]>([]);
  let downloaded = $state<[number, number][]>([]);
  let contiguousBytes = $state(0);
  let waiting = $state(true);
  let waitingFar = $state(false);
  let volume = $state(store.settings.volume);
  let muted = $state(false);
  let rate = $state(1);
  let fullscreen = $state(false);
  let idle = $state(false);
  let menu = $state<"subs" | "settings" | null>(null);
  let probe = $state<Probe | null>(null);
  let subId = $state<string | null>(null);
  let fallback = $state<string | null>(null);
  let ended = $state(false);
  let countdown = $state(0);
  let resumeFrom = $state(0);
  let hover = $state<{ x: number; t: number } | null>(null);
  let stageSize = $state({ w: 1280, h: 720 });
  let aspect = $state(16 / 9);
  let flip = $state(false);

  let jassub: JASSUB | null = null;
  let idleTimer: ReturnType<typeof setTimeout> | null = null;
  let timers: ReturnType<typeof setInterval>[] = [];
  let destroyed = false;

  const posKey = `correnteza.pos.${s.hash}:${s.fileIndex}`;
  const idx = s.videos.findIndex((v) => v.index === s.fileIndex);
  const prevEp: TorrentFile | undefined = idx > 0 ? s.videos[idx - 1] : undefined;
  const nextEp: TorrentFile | undefined = idx >= 0 && idx < s.videos.length - 1 ? s.videos[idx + 1] : undefined;
  const epName = (f: TorrentFile) => (f.name.split(/[/\\]/).pop() ?? f.name).replace(/\.[^.]+$/, "");

  const ambientOn = $derived(store.settings.ambient > 0);
  const audioTracks = $derived(probe?.tracks.filter((t) => t.kind === "audio") ?? []);
  const subs = $derived(probe?.subtitles ?? []);
  const currentSub = $derived(subs.find((x) => x.id === subId) ?? null);

  // área do vídeo: centralizada, com margem para o brilho aparecer
  const frame = $derived.by(() => {
    const pad = ambientOn && !fullscreen ? Math.round(Math.max(28, Math.min(90, Math.min(stageSize.w, stageSize.h) * 0.075))) : 0;
    const top = ambientOn && !fullscreen ? pad + 16 : pad;
    const W = stageSize.w - pad * 2;
    const H = stageSize.h - top - pad;
    let w = W;
    let h = w / aspect;
    if (h > H) {
      h = H;
      w = h * aspect;
    }
    return { left: (stageSize.w - w) / 2, top: top + (H - h) / 2, width: w, height: h };
  });

  // ---------------- tempo ----------------

  function fmt(t: number) {
    if (!isFinite(t) || t < 0) t = 0;
    const h = Math.floor(t / 3600);
    const m = Math.floor((t % 3600) / 60);
    const sec = Math.floor(t % 60);
    const ss = String(sec).padStart(2, "0");
    return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
  }

  // ---------------- peças baixadas ----------------

  async function getStates(): Promise<number[] | null> {
    const test = (window as unknown as { __testPieces?: number[] }).__testPieces;
    if (!isTauri) return test ?? null;
    try {
      return await qbt.pieceStates(s.hash);
    } catch {
      return null;
    }
  }

  async function refreshPieces() {
    if (s.complete) {
      downloaded = [[0, 1]];
      contiguousBytes = s.size;
      return;
    }
    const st = await getStates();
    if (!st || destroyed) return;
    const ps = s.pieceSize;
    const first = Math.floor(s.fileOffset / ps);
    const last = Math.floor((s.fileOffset + s.size - 1) / ps);
    const segs: [number, number][] = [];
    let run: number | null = null;
    const toFrac = (piece: number) => Math.min(1, Math.max(0, (piece * ps - s.fileOffset) / s.size));
    for (let p = first; p <= last + 1; p++) {
      const done = p <= last && st[p] === 2;
      if (done && run === null) run = p;
      if (!done && run !== null) {
        segs.push([toFrac(run), toFrac(p)]);
        run = null;
      }
    }
    downloaded = segs;
    let q = first;
    while (q <= last && st[q] === 2) q++;
    contiguousBytes = Math.max(0, Math.min(s.size, q * ps - s.fileOffset));
  }

  // ---------------- legendas ----------------

  function pickDefaultSub(list: SubTrack[]): string | null {
    if (!list.length) return null;
    const want = store.settings.subLang;
    if (want === "off") return null;
    const byLang = list.find((t) => t.language.toLowerCase().startsWith(want.slice(0, 2)) || t.language.toLowerCase() === want);
    return (byLang ?? list.find((t) => t.default) ?? list[0]).id;
  }

  async function ensureJassub() {
    if (jassub || !video || !probe) return;
    jassub = new JASSUB({
      video,
      subContent: currentSub?.content ?? "[Script Info]\nScriptType: v4.00+\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
      fonts: $state.snapshot(probe.fonts) as string[],
      queryFonts: "local",
    });
  }

  async function applySub() {
    if (!probe) return;
    if (!jassub) await ensureJassub();
    try {
      await jassub?.ready;
      if (currentSub) await jassub?.renderer.setTrack(currentSub.content);
      else await jassub?.renderer.freeTrack();
    } catch (e) {
      console.warn("legenda", e);
    }
  }

  function chooseSub(id: string | null) {
    subId = id;
    const t = subs.find((x) => x.id === id);
    store.settings.subLang = t ? t.language || store.settings.subLang : "off";
    store.saveSettings();
    applySub();
    menu = null;
  }

  async function loadProbe(first: boolean) {
    let p: Probe | null = s.probe ?? null;
    if (!p && isTauri) {
      try {
        p = await media.probe(s.token, s.complete ? null : contiguousBytes || null);
      } catch (e) {
        console.warn("probe", e);
      }
    }
    if (!p || destroyed) return;
    const before = currentSub?.content.length ?? 0;
    probe = p;
    if (first) {
      const reason = unsupportedReason(p);
      if (reason) {
        fallback = reason;
        return;
      }
      subId = pickDefaultSub(p.subtitles);
      const v = p.tracks.find((t) => t.kind === "video");
      if (v?.width && v.height) aspect = v.width / v.height;
      await applySub();
    } else if ((currentSub?.content.length ?? 0) !== before) {
      await applySub(); // chegaram mais falas da legenda
    }
  }

  // ---------------- ambient light ----------------

  let lastAmb = 0;
  function drawAmbient(force = false) {
    if (!video || !ambA || !ambB || !ambientOn || video.readyState < 2) return;
    const now = performance.now();
    if (!force && now - lastAmb < 220) return;
    lastAmb = now;
    const target = flip ? ambA : ambB;
    const ctx = target.getContext("2d", { alpha: false });
    if (!ctx) return;
    try {
      ctx.drawImage(video, 0, 0, target.width, target.height);
      flip = !flip;
    } catch {
      /* quadro ainda não disponível */
    }
  }

  function frameLoop() {
    if (destroyed || !video) return;
    drawAmbient();
    if ("requestVideoFrameCallback" in video) video.requestVideoFrameCallback(frameLoop);
    else requestAnimationFrame(frameLoop);
  }

  // ---------------- controles ----------------

  function poke() {
    idle = false;
    if (idleTimer) clearTimeout(idleTimer);
    idleTimer = setTimeout(() => {
      if (playing && !menu) idle = true;
    }, 2600);
  }

  function toggle() {
    if (!video || fallback) return;
    if (video.paused) video.play().catch(() => {});
    else video.pause();
    poke();
  }

  function seekTo(t: number) {
    if (!video) return;
    const d = duration || video.duration || 0;
    t = Math.max(0, Math.min(d ? d - 0.5 : t, t));
    const frac = d ? t / d : 0;
    waitingFar = !s.complete && !downloaded.some(([a, b]) => frac >= a && frac <= b);
    video.currentTime = t;
    ended = false;
    poke();
  }

  function setVolume(v: number) {
    volume = Math.max(0, Math.min(1, v));
    if (video) video.volume = volume;
    muted = volume === 0;
    if (video) video.muted = muted;
    store.settings.volume = volume;
    store.saveSettings();
  }

  function toggleMute() {
    muted = !muted;
    if (video) video.muted = muted;
  }

  async function setFullscreen(on: boolean) {
    fullscreen = on;
    if (isTauri) {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().setFullscreen(on);
    } else if (on) await document.documentElement.requestFullscreen?.().catch(() => {});
    else if (document.fullscreenElement) await document.exitFullscreen().catch(() => {});
  }

  function setAmbient(v: number) {
    store.settings.ambient = v;
    store.saveSettings();
    requestAnimationFrame(() => drawAmbient(true));
  }

  function setRate(r: number) {
    rate = r;
    if (video) video.playbackRate = r;
  }

  function savePos() {
    if (!video || !duration) return;
    const t = video.currentTime;
    try {
      if (t > 15 && t < duration - 60) localStorage.setItem(posKey, String(Math.floor(t)));
      else if (t >= duration - 60) localStorage.removeItem(posKey);
    } catch {
      /* sem armazenamento */
    }
  }

  async function close() {
    savePos();
    if (fullscreen) await setFullscreen(false);
    await closePlayer();
  }

  async function goEpisode(f: TorrentFile | undefined) {
    if (!f) return;
    savePos();
    await watch(s.hash, f);
  }

  async function toMpv() {
    savePos();
    const at = video?.currentTime ?? 0;
    if (fullscreen) await setFullscreen(false);
    await openCurrentInMpv(at);
  }

  function onKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest("input, select, textarea")) return;
    const k = e.key;
    let handled = true;
    if (k === " " || k === "k") toggle();
    else if (k === "ArrowLeft") seekTo((video?.currentTime ?? 0) - 5);
    else if (k === "ArrowRight") seekTo((video?.currentTime ?? 0) + 5);
    else if (k === "j") seekTo((video?.currentTime ?? 0) - 10);
    else if (k === "l") seekTo((video?.currentTime ?? 0) + 10);
    else if (k === "ArrowUp") setVolume(volume + 0.05);
    else if (k === "ArrowDown") setVolume(volume - 0.05);
    else if (k === "m") toggleMute();
    else if (k === "f") setFullscreen(!fullscreen);
    else if (k === "c" && subs.length) {
      const i = subs.findIndex((x) => x.id === subId);
      chooseSub(i + 1 < subs.length ? subs[i + 1].id : null);
    } else if (k === "N" && nextEp) goEpisode(nextEp);
    else if (k === "Escape") {
      if (menu) menu = null;
      else if (fullscreen) setFullscreen(false);
      else close();
    } else handled = false;
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
      poke();
    }
  }

  // ---------------- barra de progresso ----------------

  let barEl: HTMLDivElement | undefined = $state();
  let dragging = false;

  function fracAt(e: PointerEvent) {
    const r = barEl!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
  }

  function barDown(e: PointerEvent) {
    dragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    current = fracAt(e) * duration;
  }
  function barMove(e: PointerEvent) {
    const f = fracAt(e);
    hover = { x: f * barEl!.clientWidth, t: f * duration };
    if (dragging) current = f * duration;
  }
  function barUp(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    seekTo(fracAt(e) * duration);
  }

  // ---------------- ciclo de vida ----------------

  onMount(() => {
    const ro = new ResizeObserver(([en]) => (stageSize = { w: en.contentRect.width, h: en.contentRect.height }));
    if (stage) ro.observe(stage);
    refreshPieces().then(() => loadProbe(true));
    if (!s.complete) {
      timers.push(setInterval(refreshPieces, 2000));
      timers.push(setInterval(() => loadProbe(false), 20000));
    }
    timers.push(setInterval(savePos, 5000));
    try {
      resumeFrom = Number(localStorage.getItem(posKey) || 0);
    } catch {
      resumeFrom = 0;
    }
    frameLoop();
    poke();
    return () => ro.disconnect();
  });

  onDestroy(() => {
    destroyed = true;
    timers.forEach(clearInterval);
    if (idleTimer) clearTimeout(idleTimer);
    jassub?.destroy().catch(() => {});
    jassub = null;
  });

  function onMeta() {
    if (!video) return;
    duration = isFinite(video.duration) ? video.duration : (probe?.durationMs ?? 0) / 1000;
    if (video.videoWidth && video.videoHeight) aspect = video.videoWidth / video.videoHeight;
    video.volume = volume;
    if (resumeFrom > 15 && resumeFrom < duration - 30) {
      video.currentTime = resumeFrom;
      store.toast(`Continuando de ${fmt(resumeFrom)}`, "info", 5000, {
        label: "Do início",
        run: () => seekTo(0),
      });
    }
    if (!fallback) video.play().catch(() => {});
  }

  function onProgress() {
    if (!video) return;
    const d = duration || 1;
    const out: [number, number][] = [];
    for (let i = 0; i < video.buffered.length; i++) out.push([video.buffered.start(i) / d, video.buffered.end(i) / d]);
    buffered = out;
  }

  function onError() {
    if (!video?.error) return;
    // erro de decodificação/formato: manda pro MPV
    if (video.error.code === 3 || video.error.code === 4) fallback = "o formato desse arquivo não é suportado pelo player interno";
  }

  function onEnded() {
    playing = false;
    try {
      localStorage.removeItem(posKey);
    } catch {
      /* ok */
    }
    if (nextEp) {
      ended = true;
      countdown = 8;
      const id = setInterval(() => {
        if (!ended) return clearInterval(id);
        countdown--;
        if (countdown <= 0) {
          clearInterval(id);
          goEpisode(nextEp);
        }
      }, 1000);
    }
  }

  $effect(() => {
    if (!fallback) return;
    video?.pause();
  });

  const volIcon = $derived(muted || volume === 0 ? "volumeX" : volume < 0.5 ? "volumeLow" : "volume");
  const playedFrac = $derived(duration ? current / duration : 0);
  const AMB_LEVELS = [
    { v: 0, label: "Desligado" },
    { v: 0.45, label: "Suave" },
    { v: 0.75, label: "Médio" },
    { v: 1, label: "Forte" },
  ];
  const RATES = [0.75, 1, 1.25, 1.5, 2];
</script>

<svelte:window onkeydown={onKey} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="player" class:idle class:fs={fullscreen} onmousemove={poke} onmouseleave={() => playing && !menu && (idle = true)}>
  <div class="stage" bind:this={stage}>
    {#if ambientOn}
      <div
        class="ambient"
        style:left="{frame.left}px"
        style:top="{frame.top}px"
        style:width="{frame.width}px"
        style:height="{frame.height}px"
        style:--amb={store.settings.ambient}
      >
        <canvas bind:this={ambA} width="48" height="27" class:on={!flip}></canvas>
        <canvas bind:this={ambB} width="48" height="27" class:on={flip}></canvas>
      </div>
    {/if}

    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="frame"
      style:left="{frame.left}px"
      style:top="{frame.top}px"
      style:width="{frame.width}px"
      style:height="{frame.height}px"
      class:rounded={ambientOn && !fullscreen}
      onclick={() => (menu ? (menu = null) : toggle())}
      ondblclick={() => setFullscreen(!fullscreen)}
      onwheel={(e) => setVolume(volume + (e.deltaY < 0 ? 0.05 : -0.05))}
    >
      <!-- svelte-ignore a11y_media_has_caption -->
      <video
        bind:this={video}
        src={s.url}
        crossorigin="anonymous"
        preload="auto"
        onloadedmetadata={onMeta}
        ontimeupdate={() => !dragging && (current = video?.currentTime ?? 0)}
        ondurationchange={() => video && isFinite(video.duration) && (duration = video.duration)}
        onplay={() => {
          if (fallback) return video?.pause();
          playing = true;
          ended = false;
          poke();
        }}
        onpause={() => {
          playing = false;
          idle = false;
          savePos();
        }}
        onwaiting={() => (waiting = true)}
        onplaying={() => {
          waiting = false;
          waitingFar = false;
        }}
        oncanplay={() => {
          waiting = false;
          drawAmbient(true);
        }}
        onseeked={() => drawAmbient(true)}
        onprogress={onProgress}
        onerror={onError}
        onended={onEnded}
      ></video>
    </div>

    {#if waiting && !fallback}
      <div class="center-msg">
        <div class="spinner"></div>
        {#if waitingFar}
          <p>Essa parte ainda não baixou. Esperando chegar…</p>
        {/if}
      </div>
    {/if}

    {#if fallback}
      <div class="card">
        <h3>O player interno não toca esse arquivo</h3>
        <p>Motivo: {fallback}. O MPV toca qualquer formato e começa do mesmo ponto.</p>
        <div class="card-actions">
          <button class="btn ghost" onclick={close}>Voltar</button>
          <button class="btn primary" onclick={toMpv}><Icon name="screen" size={15} /> Abrir no MPV</button>
        </div>
      </div>
    {/if}

    {#if ended && nextEp}
      <div class="card next">
        <div class="label">Próximo episódio em {countdown}s</div>
        <h3>{epName(nextEp)}</h3>
        <div class="card-actions">
          <button class="btn ghost" onclick={() => (ended = false)}>Ficar aqui</button>
          <button class="btn primary" onclick={() => goEpisode(nextEp)}><Icon name="next" size={14} /> Assistir agora</button>
        </div>
      </div>
    {/if}
  </div>

  <header class="top">
    <button class="icon-btn big" title="Voltar (Esc)" onclick={close}><Icon name="arrowLeft" size={20} /></button>
    <div class="titles">
      <div class="title ellipsis">{s.title}</div>
      {#if s.torrentName && s.torrentName !== s.title}<div class="sub ellipsis">{s.torrentName}</div>{/if}
    </div>
    {#if !s.complete}
      <div class="dl-chip num" title="Baixado em sequência a partir do começo">
        <Icon name="down" size={13} />
        {Math.round((contiguousBytes / s.size) * 100)}% pronto
      </div>
    {/if}
  </header>

  <footer class="controls">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="bar"
      bind:this={barEl}
      onpointerdown={barDown}
      onpointermove={barMove}
      onpointerup={barUp}
      onpointerleave={() => (hover = null)}
    >
      <div class="track">
        {#each downloaded as [a, b]}<i class="dl" style:left="{a * 100}%" style:width="{(b - a) * 100}%"></i>{/each}
        {#each buffered as [a, b]}<i class="buf" style:left="{a * 100}%" style:width="{(b - a) * 100}%"></i>{/each}
        <i class="played" style:width="{playedFrac * 100}%"></i>
      </div>
      <span class="knob" style:left="{playedFrac * 100}%"></span>
      {#if hover}
        <span class="tip num" style:left="{hover.x}px">{fmt(hover.t)}</span>
      {/if}
    </div>

    <div class="row">
      <button class="icon-btn" title={playing ? "Pausar (espaço)" : "Assistir (espaço)"} onclick={toggle}>
        <Icon name={playing ? "pause" : "play"} size={20} fill={!playing} stroke={playing ? 2.2 : 1.6} />
      </button>
      <button class="icon-btn" title="Voltar 10s (J)" onclick={() => seekTo(current - 10)}><Icon name="back10" size={18} /></button>
      <button class="icon-btn" title="Avançar 10s (L)" onclick={() => seekTo(current + 10)}><Icon name="fwd10" size={18} /></button>
      {#if s.videos.length > 1}
        <button class="icon-btn" title={prevEp ? `Anterior: ${epName(prevEp)}` : "Primeiro episódio"} disabled={!prevEp} onclick={() => goEpisode(prevEp)}>
          <Icon name="prev" size={16} />
        </button>
        <button class="icon-btn" title={nextEp ? `Próximo: ${epName(nextEp)} (Shift+N)` : "Último episódio"} disabled={!nextEp} onclick={() => goEpisode(nextEp)}>
          <Icon name="next" size={16} />
        </button>
      {/if}
      <div class="vol">
        <button class="icon-btn" title="Mudo (M)" onclick={toggleMute}><Icon name={volIcon} size={19} /></button>
        <input type="range" min="0" max="1" step="0.01" value={muted ? 0 : volume} oninput={(e) => setVolume(+(e.currentTarget as HTMLInputElement).value)} />
      </div>
      <span class="time num">{fmt(current)} <span class="dim">/ {fmt(duration)}</span></span>

      <div class="grow"></div>

      {#if subs.length}
        <button class="icon-btn" class:on={!!subId} title="Legendas (C)" onclick={() => (menu = menu === "subs" ? null : "subs")}>
          <Icon name="cc" size={19} />
        </button>
      {/if}
      <button class="icon-btn" class:on={ambientOn} title="Ambient light" onclick={() => setAmbient(ambientOn ? 0 : 0.75)}>
        <Icon name="glow" size={19} />
      </button>
      <button class="icon-btn" title="Ajustes do player" onclick={() => (menu = menu === "settings" ? null : "settings")}>
        <Icon name="gear" size={18} />
      </button>
      <button class="icon-btn" title={fullscreen ? "Sair da tela cheia (F)" : "Tela cheia (F)"} onclick={() => setFullscreen(!fullscreen)}>
        <Icon name={fullscreen ? "minimize" : "maximize"} size={18} />
      </button>
    </div>

    {#if menu === "subs"}
      <div class="pop">
        <div class="pop-title">Legendas</div>
        <button class="opt" class:sel={!subId} onclick={() => chooseSub(null)}>
          <span class="mark">{#if !subId}<Icon name="check" size={14} />{/if}</span> Desligada
        </button>
        {#each subs as t}
          <button class="opt" class:sel={subId === t.id} onclick={() => chooseSub(t.id)}>
            <span class="mark">{#if subId === t.id}<Icon name="check" size={14} />{/if}</span>
            <span class="ellipsis">{t.label}</span>
            {#if t.languageName && t.languageName !== t.label}<span class="dim small">{t.languageName}</span>{/if}
            {#if t.external}<span class="dim small">arquivo</span>{/if}
          </button>
        {/each}
        {#if probe && !probe.complete}
          <div class="note">Falas mais para a frente aparecem conforme o arquivo baixa.</div>
        {/if}
      </div>
    {:else if menu === "settings"}
      <div class="pop wide">
        <div class="pop-title">Ambient light</div>
        <div class="seg">
          {#each AMB_LEVELS as l}
            <button class:on={Math.abs(store.settings.ambient - l.v) < 0.01} onclick={() => setAmbient(l.v)}>{l.label}</button>
          {/each}
        </div>
        <div class="pop-title">Velocidade</div>
        <div class="seg">
          {#each RATES as r}
            <button class:on={rate === r} onclick={() => setRate(r)}>{String(r).replace(".", ",")}×</button>
          {/each}
        </div>
        {#if audioTracks.length}
          <div class="pop-title">Áudio</div>
          <div class="note">
            {#each audioTracks.filter((a, i) => a.default || i === 0).slice(0, 1) as a}
              <div>Tocando: {a.name || langName(a.language) || "faixa padrão"}</div>
            {/each}
            {#if audioTracks.length > 1}
              <div class="dim">Esse arquivo tem {audioTracks.length} áudios. Para trocar, abra no MPV.</div>
            {/if}
          </div>
        {/if}
        <button class="opt mpv" onclick={toMpv}><Icon name="screen" size={15} /> Abrir no MPV a partir daqui</button>
      </div>
    {/if}
  </footer>
</div>

<style>
  .player {
    position: fixed;
    inset: 0;
    z-index: 45;
    background: #070708;
    color: #eee;
    overflow: hidden;
    animation: in 0.2s ease;
  }
  .player.idle {
    cursor: none;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
  .stage {
    position: absolute;
    inset: 0;
  }

  /* brilho ambiente: miniatura do quadro atual, ampliada e desfocada */
  .ambient {
    position: absolute;
    pointer-events: none;
    transform: scale(1.22);
    opacity: var(--amb);
    transition: opacity 0.4s ease;
    filter: blur(72px) saturate(1.7);
  }
  .ambient canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    transition: opacity 0.9s ease;
  }
  .ambient canvas.on {
    opacity: 1;
  }

  .frame {
    position: absolute;
    overflow: hidden;
    background: #000;
    transition: border-radius 0.2s;
  }
  .frame.rounded {
    border-radius: 12px;
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.45);
  }
  video {
    width: 100%;
    height: 100%;
    display: block;
    object-fit: contain;
  }
  .frame :global(canvas) {
    pointer-events: none;
  }

  .center-msg {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    pointer-events: none;
  }
  .center-msg p {
    margin: 0;
    padding: 7px 14px;
    border-radius: 8px;
    background: rgba(10, 10, 12, 0.75);
    font-size: 13px;
  }
  .spinner {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    border: 3px solid rgba(255, 255, 255, 0.18);
    border-top-color: var(--accent);
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .card {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: 440px;
    padding: 20px 22px;
    background: rgba(24, 25, 28, 0.94);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5);
  }
  .card.next {
    top: auto;
    left: auto;
    right: 28px;
    bottom: 110px;
    transform: none;
    width: 340px;
  }
  .card h3 {
    margin: 4px 0 6px;
    font-size: 15px;
    font-weight: 600;
  }
  .card p {
    margin: 0 0 16px;
    color: var(--dim);
  }
  .card-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
  }

  /* barras */
  .top,
  .controls {
    position: absolute;
    left: 0;
    right: 0;
    transition: opacity 0.25s ease;
  }
  .idle .top,
  .idle .controls {
    opacity: 0;
    pointer-events: none;
  }
  .top {
    top: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px 26px;
    background: linear-gradient(rgba(0, 0, 0, 0.62), transparent);
  }
  .titles {
    min-width: 0;
    flex: 1;
  }
  .title {
    font-weight: 600;
    font-size: 14.5px;
  }
  .sub {
    font-size: 12px;
    color: rgba(255, 255, 255, 0.55);
  }
  .dl-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: 6px;
    background: rgba(232, 163, 61, 0.16);
    color: var(--accent);
    font-size: 11.5px;
  }
  .icon-btn {
    width: 36px;
    height: 36px;
    color: rgba(255, 255, 255, 0.85);
  }
  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #fff;
  }
  .icon-btn:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .icon-btn.on {
    color: var(--accent);
    background: none;
  }
  .icon-btn.big {
    width: 38px;
    height: 38px;
  }

  .controls {
    bottom: 0;
    padding: 34px 16px 10px;
    background: linear-gradient(transparent, rgba(0, 0, 0, 0.72));
  }
  .bar {
    position: relative;
    height: 18px;
    display: flex;
    align-items: center;
    cursor: pointer;
    margin: 0 4px;
    touch-action: none;
  }
  .track {
    position: relative;
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.16);
    overflow: hidden;
    transition: height 0.12s;
  }
  .bar:hover .track {
    height: 6px;
  }
  .track i {
    position: absolute;
    top: 0;
    bottom: 0;
  }
  .track .dl {
    background: rgba(232, 163, 61, 0.28);
  }
  .track .buf {
    background: rgba(255, 255, 255, 0.28);
  }
  .track .played {
    left: 0;
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 50%;
    width: 13px;
    height: 13px;
    margin: -6.5px 0 0 -6.5px;
    border-radius: 50%;
    background: var(--accent);
    transform: scale(0);
    transition: transform 0.12s;
  }
  .bar:hover .knob {
    transform: scale(1);
  }
  .tip {
    position: absolute;
    bottom: 22px;
    transform: translateX(-50%);
    padding: 3px 7px;
    border-radius: 5px;
    background: rgba(20, 20, 22, 0.92);
    font-size: 11.5px;
    pointer-events: none;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-top: 6px;
  }
  .grow {
    flex: 1;
  }
  .vol {
    display: flex;
    align-items: center;
  }
  .vol input {
    width: 0;
    opacity: 0;
    transition: width 0.18s, opacity 0.18s;
    accent-color: var(--accent);
  }
  .vol:hover input,
  .vol:focus-within input {
    width: 84px;
    opacity: 1;
    margin-right: 6px;
  }
  .time {
    margin-left: 8px;
    font-size: 12.5px;
  }
  .dim {
    color: rgba(255, 255, 255, 0.5);
  }
  .small {
    font-size: 11px;
  }

  .pop {
    position: absolute;
    right: 16px;
    bottom: 64px;
    width: 280px;
    max-height: 60vh;
    overflow-y: auto;
    padding: 8px;
    background: rgba(24, 25, 28, 0.96);
    border: 1px solid var(--line-2);
    border-radius: 10px;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.5);
  }
  .pop.wide {
    width: 330px;
  }
  .pop-title {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--faint);
    padding: 8px 8px 6px;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 32px;
    padding: 0 8px;
    border-radius: 6px;
    text-align: left;
    color: var(--text);
  }
  .opt:hover {
    background: rgba(255, 255, 255, 0.07);
  }
  .opt.sel {
    color: var(--accent);
  }
  .opt .ellipsis {
    flex: 1;
    min-width: 0;
  }
  .mark {
    width: 16px;
    display: grid;
    place-items: center;
  }
  .opt.mpv {
    margin-top: 6px;
    border-top: 1px solid var(--line-2);
    border-radius: 0 0 6px 6px;
    height: 38px;
    color: var(--dim);
  }
  .seg {
    display: flex;
    gap: 2px;
    padding: 2px;
    margin: 0 6px 6px;
    background: rgba(0, 0, 0, 0.35);
    border-radius: 7px;
  }
  .seg button {
    flex: 1;
    height: 28px;
    border-radius: 5px;
    color: var(--dim);
    font-size: 12.5px;
  }
  .seg button:hover {
    color: var(--text);
  }
  .seg button.on {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text);
  }
  .note {
    padding: 2px 8px 8px;
    font-size: 12px;
    color: var(--dim);
    line-height: 1.5;
  }
</style>
