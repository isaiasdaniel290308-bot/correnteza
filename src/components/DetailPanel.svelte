<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { qbt, sys, type Torrent, type TorrentFile, type Properties, type Tracker, type Peer } from "../lib/api";
  import { bytes, speed, eta, percent, ratio, date, duration, statusOf, statusLabel, isPaused } from "../lib/format";
  import { categoryColor, isVideo } from "../lib/organize";
  import { watch, watchBiggest } from "../lib/watch";
  import Icon from "./Icon.svelte";
  import SpeedChart from "./SpeedChart.svelte";

  let { torrent: t }: { torrent: Torrent } = $props();

  type Tab = "geral" | "arquivos" | "trackers" | "pares";
  let tab = $state<Tab>("geral");
  let files = $state<TorrentFile[]>([]);
  let info = $state<Properties | null>(null);
  let trackers = $state<Tracker[]>([]);
  let peers = $state<Peer[]>([]);
  let fileFilter = $state("");

  const hash = $derived(t.hash);
  const st = $derived(statusOf(t.state, t.progress));
  const paused = $derived(isPaused(t.state));

  async function refresh(h: string, which: Tab) {
    try {
      if (which === "geral") info = await qbt.properties(h);
      else if (which === "arquivos") files = await qbt.files(h);
      else if (which === "trackers") trackers = (await qbt.trackers(h)).filter((x) => !x.url.startsWith("**"));
      else {
        const p = await qbt.peers(h);
        peers = Object.values(p.peers ?? {}).sort((a, b) => b.dl_speed + b.up_speed - (a.dl_speed + a.up_speed));
      }
    } catch {
      /* torrent pode ter sido removido */
    }
  }

  $effect(() => {
    const h = hash;
    const which = tab;
    files = [];
    trackers = [];
    peers = [];
    refresh(h, which);
    const id = setInterval(() => refresh(h, which), which === "geral" ? 3000 : 2000);
    return () => clearInterval(id);
  });

  // arquivos: tira a pasta raiz do nome para ficar legível
  const root = $derived.by(() => {
    if (files.length < 2) return "";
    const first = files[0].name.split("/")[0];
    return files.every((f) => f.name.startsWith(first + "/")) ? first + "/" : "";
  });

  const shownFiles = $derived.by(() => {
    const q = fileFilter.trim().toLowerCase();
    const list = [...files].sort((a, b) => a.name.localeCompare(b.name, "pt-BR", { numeric: true }));
    return q ? list.filter((f) => f.name.toLowerCase().includes(q)) : list;
  });

  async function setPrio(f: TorrentFile, p: number) {
    f.priority = p;
    await store.run("Prioridade", () => qbt.filePrio(hash, [f.index], p));
  }

  async function setAll(p: number) {
    const ids = shownFiles.map((f) => f.index);
    shownFiles.forEach((f) => (f.priority = p));
    await store.run("Prioridade", () => qbt.filePrio(hash, ids, p));
  }

  const PRIOS = [
    { v: 0, label: "Não baixar" },
    { v: 1, label: "Normal" },
    { v: 6, label: "Alta" },
    { v: 7, label: "Máxima" },
  ];

  const trackerStatus = ["Desativado", "Ainda não contatado", "Funcionando", "Atualizando", "Sem resposta"];
</script>

<aside class="panel">
  <header>
    <div class="head-top">
      <span class="badge st-{st}">{statusLabel[st]}</span>
      {#if t.category}
        <span class="cat" style:--c={categoryColor(t.category)}>{t.category}</span>
      {/if}
      <div class="grow"></div>
      <button class="icon-btn" title="Fechar" onclick={() => (store.focused = null)}><Icon name="x" /></button>
    </div>
    <h2 class="selectable">{t.name}</h2>
    <div class="actions">
      <button class="btn" onclick={() => store.run("Ação", () => (paused ? qbt.start([hash]) : qbt.stop([hash])))}>
        <Icon name={paused ? "play" : "pause"} size={15} />
        {paused ? "Retomar" : "Pausar"}
      </button>
      <button class="btn" onclick={() => store.run("Assistir", () => watchBiggest(hash))}>
        <Icon name="screen" size={15} /> Assistir
      </button>
      <button class="icon-btn" title="Abrir pasta" onclick={() => sys.reveal(t.content_path || t.save_path)}><Icon name="folder" /></button>
    </div>
  </header>

  <nav class="tabs">
    {#each [["geral", "Geral"], ["arquivos", "Arquivos"], ["trackers", "Trackers"], ["pares", "Pares"]] as [id, label]}
      <button class:on={tab === id} onclick={() => (tab = id as Tab)}>{label}</button>
    {/each}
  </nav>

  <div class="content scroll">
    {#if tab === "geral"}
      <div class="progress-block">
        <div class="big num">{percent(t.progress)}</div>
        <div class="of num">{bytes(t.size - t.amount_left)} de {bytes(t.size)}</div>
        <div class="bar thick"><i style:width="{t.progress * 100}%"></i></div>
        <div class="speeds num">
          <span class="dl">↓ {speed(t.dlspeed)}</span>
          <span class="ul">↑ {speed(t.upspeed)}</span>
          {#if t.progress < 1 && !paused}<span class="dim">falta {eta(t.eta)}</span>{/if}
        </div>
      </div>

      <div class="chart-box">
        <SpeedChart samples={store.torrentHistory[hash] ?? []} tick={store.historyTick} height={120} span={300} />
        <div class="chart-cap">últimos 5 minutos</div>
      </div>

      <dl class="facts">
        <dt>Baixado</dt><dd class="num">{bytes(t.downloaded)}</dd>
        <dt>Enviado</dt><dd class="num">{bytes(t.uploaded)}</dd>
        <dt>Ratio</dt><dd class="num">{ratio(t.ratio)}</dd>
        <dt>Fontes</dt><dd class="num">{t.num_seeds} de {t.num_complete}</dd>
        <dt>Pares</dt><dd class="num">{t.num_leechs} de {t.num_incomplete}</dd>
        <dt>Disponibilidade</dt><dd class="num">{t.availability >= 0 ? t.availability.toFixed(2).replace(".", ",") : "—"}</dd>
        <dt>Tempo ativo</dt><dd>{duration(t.time_active)}</dd>
        <dt>Adicionado</dt><dd>{date(t.added_on)}</dd>
        {#if t.completion_on > 0}<dt>Concluído</dt><dd>{date(t.completion_on)}</dd>{/if}
        {#if info}
          <dt>Peças</dt><dd class="num">{info.pieces_have} de {info.pieces_num} · {bytes(info.piece_size)}</dd>
          <dt>Desperdiçado</dt><dd class="num">{bytes(info.total_wasted)}</dd>
        {/if}
        <dt>Sequencial</dt>
        <dd>
          <label class="check"><input type="checkbox" checked={t.seq_dl} onchange={() => store.run("Sequencial", () => qbt.toggleSequential([hash]))} /> em ordem</label>
        </dd>
        <dt>Pasta</dt><dd class="selectable path">{t.save_path}</dd>
        {#if info?.comment}<dt>Comentário</dt><dd class="selectable path">{info.comment}</dd>{/if}
        <dt>Hash</dt><dd class="selectable path num">{hash}</dd>
      </dl>
    {:else if tab === "arquivos"}
      <div class="files-top">
        <input class="field" placeholder="Filtrar arquivos" bind:value={fileFilter} />
        <select class="field all" onchange={(e) => { const v = +(e.currentTarget as HTMLSelectElement).value; if (v >= 0) setAll(v); (e.currentTarget as HTMLSelectElement).value = "-1"; }}>
          <option value="-1">Todos…</option>
          {#each PRIOS as p}<option value={p.v}>{p.label}</option>{/each}
        </select>
      </div>
      {#if !files.length}
        <div class="dim pad">{t.state.includes("meta") ? "Esperando os dados do torrent…" : "Carregando…"}</div>
      {/if}
      {#each shownFiles as f (f.index)}
        {@const rel = f.name.slice(root.length)}
        {@const parts = rel.split("/")}
        {@const base = parts.pop()}
        <div class="file" class:skip={f.priority === 0}>
          <input type="checkbox" checked={f.priority > 0} onchange={(e) => setPrio(f, (e.currentTarget as HTMLInputElement).checked ? 1 : 0)} />
          <div class="fmain">
            <div class="fname" title={f.name}>
              {#if parts.length}<span class="dir">{parts.join(" / ")} /</span>{/if}
              {base}
            </div>
            <div class="fmeta">
              <div class="bar"><i style:width="{f.progress * 100}%"></i></div>
              <span class="num">{percent(f.progress, 0)} · {bytes(f.size)}</span>
            </div>
          </div>
          {#if isVideo(f.name)}
            <button class="icon-btn" title="Assistir" onclick={() => store.run("Assistir", () => watch(hash, f))}><Icon name="screen" size={15} /></button>
          {/if}
          <select class="prio" value={f.priority} onchange={(e) => setPrio(f, +(e.currentTarget as HTMLSelectElement).value)}>
            {#each PRIOS as p}<option value={p.v}>{p.label}</option>{/each}
          </select>
        </div>
      {/each}
    {:else if tab === "trackers"}
      {#each trackers as tr}
        <div class="tracker">
          <div class="ellipsis selectable url" title={tr.url}>{tr.url}</div>
          <div class="tmeta">
            <span class="dot" style:background={tr.status === 2 ? "var(--ok)" : tr.status === 4 ? "var(--err)" : "var(--faint)"}></span>
            {trackerStatus[tr.status] ?? "—"}
            <span class="num dim">· {tr.num_seeds >= 0 ? tr.num_seeds : "?"} fontes · {tr.num_leeches >= 0 ? tr.num_leeches : "?"} pares</span>
          </div>
          {#if tr.msg}<div class="dim small">{tr.msg}</div>{/if}
        </div>
      {:else}
        <div class="dim pad">Nenhum tracker (só DHT/PeX).</div>
      {/each}
    {:else}
      {#each peers as p}
        <div class="peer">
          <div class="pl">
            <div class="ellipsis">{p.client || "Cliente desconhecido"}</div>
            <div class="num dim small">{p.ip}{p.country ? ` · ${p.country}` : ""}</div>
          </div>
          <div class="pr num">
            <span class="dl">↓ {speed(p.dl_speed)}</span>
            <span class="ul">↑ {speed(p.up_speed)}</span>
          </div>
          <div class="pp num dim">{percent(p.progress, 0)}</div>
        </div>
      {:else}
        <div class="dim pad">Nenhum par conectado agora.</div>
      {/each}
    {/if}
  </div>
</aside>

<style>
  .panel {
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border-left: 1px solid var(--line);
  }
  header {
    padding: 12px 16px 14px;
    border-bottom: 1px solid var(--line);
  }
  .head-top {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .grow {
    flex: 1;
  }
  h2 {
    margin: 10px 0 12px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
    word-break: break-word;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .badge {
    font-size: 11px;
    font-weight: 500;
    padding: 0 7px;
    height: 20px;
    line-height: 20px;
    border-radius: 4px;
    background: var(--raised);
    color: var(--dim);
  }
  .badge.st-baixando {
    color: var(--accent);
    background: var(--accent-soft);
  }
  .badge.st-semeando {
    color: var(--up);
    background: var(--up-soft);
  }
  .badge.st-concluido {
    color: var(--ok);
    background: rgba(143, 176, 122, 0.13);
  }
  .badge.st-erro {
    color: var(--err);
    background: rgba(217, 112, 90, 0.13);
  }
  .cat {
    font-size: 11px;
    padding: 0 7px;
    height: 20px;
    line-height: 20px;
    border-radius: 4px;
    color: var(--c);
    background: color-mix(in srgb, var(--c) 14%, transparent);
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 0 10px;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    height: 36px;
    padding: 0 10px;
    color: var(--faint);
    font-weight: 500;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
  }
  .tabs button:hover {
    color: var(--dim);
  }
  .tabs button.on {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .content {
    flex: 1;
    min-height: 0;
    padding: 14px 16px 24px;
  }
  .progress-block .big {
    font-size: 26px;
    font-weight: 500;
    letter-spacing: -0.02em;
  }
  .of {
    color: var(--dim);
    margin: 2px 0 10px;
  }
  .bar.thick {
    height: 5px;
  }
  .speeds {
    display: flex;
    gap: 14px;
    margin-top: 10px;
  }
  .dl {
    color: var(--accent);
  }
  .ul {
    color: var(--up);
  }
  .dim {
    color: var(--faint);
  }
  .small {
    font-size: 11.5px;
  }
  .pad {
    padding: 20px 0;
  }
  .chart-box {
    margin: 18px -6px 0;
    padding: 6px;
    background: var(--bg);
    border-radius: 8px;
  }
  .chart-cap {
    font-size: 10.5px;
    color: var(--faint);
    text-align: right;
    padding: 2px 4px 0;
  }
  .facts {
    display: grid;
    grid-template-columns: 112px 1fr;
    row-gap: 9px;
    margin: 18px 0 0;
  }
  dt {
    color: var(--faint);
  }
  dd {
    margin: 0;
    min-width: 0;
  }
  .path {
    word-break: break-all;
    color: var(--dim);
    font-size: 12px;
  }

  .files-top {
    display: flex;
    gap: 6px;
    margin-bottom: 10px;
  }
  .files-top .all {
    width: 110px;
    flex: none;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 7px 0;
    border-bottom: 1px solid var(--line);
  }
  .file.skip .fname {
    color: var(--faint);
    text-decoration: line-through;
    text-decoration-color: rgba(255, 255, 255, 0.15);
  }
  .fmain {
    flex: 1;
    min-width: 0;
  }
  .fname {
    font-size: 12.5px;
    line-height: 1.35;
    word-break: break-word;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .dir {
    color: var(--faint);
    margin-right: 3px;
  }
  .fmeta {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 5px;
    color: var(--faint);
  }
  .fmeta .bar {
    flex: 1;
  }
  .fmeta .num {
    font-size: 11px;
    white-space: nowrap;
  }
  .prio {
    background: transparent;
    border: 1px solid var(--line-2);
    border-radius: 5px;
    height: 26px;
    font-size: 12px;
    color: var(--dim);
    padding: 0 2px;
  }
  .tracker {
    padding: 9px 0;
    border-bottom: 1px solid var(--line);
  }
  .url {
    font-size: 12.5px;
  }
  .tmeta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    font-size: 12px;
    color: var(--dim);
  }
  .peer {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line);
  }
  .pl {
    flex: 1;
    min-width: 0;
  }
  .pr {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 11.5px;
  }
  .pp {
    width: 40px;
    text-align: right;
  }
</style>
