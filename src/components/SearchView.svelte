<script lang="ts">
  import { onDestroy } from "svelte";
  import { store } from "../lib/store.svelte";
  import { qbt, openUrl, type SearchResult, type SearchPlugin } from "../lib/api";
  import { bytes } from "../lib/format";
  import Icon from "./Icon.svelte";

  let pattern = $state("");
  let category = $state("all");
  let results = $state<SearchResult[]>([]);
  let running = $state(false);
  let searchId = $state<number | null>(null);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let plugins = $state<SearchPlugin[] | null>(null);
  let pluginError = $state("");
  let showPlugins = $state(false);
  let pluginUrl = $state("");
  let added = $state<Set<string>>(new Set());
  let sortKey = $state<"nbSeeders" | "fileSize" | "fileName">("nbSeeders");
  let minSeeds = $state(0);
  let addCategory = $state("");

  const CATS = [
    ["all", "Tudo"],
    ["anime", "Anime"],
    ["movies", "Filmes"],
    ["tv", "Séries"],
    ["games", "Jogos"],
    ["music", "Música"],
    ["books", "Livros"],
    ["software", "Programas"],
  ];

  async function loadPlugins() {
    try {
      plugins = await qbt.search.plugins();
      pluginError = "";
    } catch (e) {
      plugins = [];
      pluginError = String((e as Error).message ?? e);
    }
  }
  loadPlugins();

  const enabledCount = $derived(plugins?.filter((p) => p.enabled).length ?? 0);

  const shown = $derived.by(() => {
    const arr = results.filter((r) => (r.nbSeeders ?? 0) >= minSeeds);
    const seen = new Set<string>();
    const unique = arr.filter((r) => {
      const k = r.fileName + r.fileSize;
      if (seen.has(k)) return false;
      seen.add(k);
      return true;
    });
    return unique.sort((a, b) =>
      sortKey === "fileName" ? a.fileName.localeCompare(b.fileName, "pt-BR") : (b[sortKey] as number) - (a[sortKey] as number)
    );
  });

  async function start() {
    const q = pattern.trim();
    if (!q) return;
    await stop();
    results = [];
    running = true;
    try {
      const r = await qbt.search.start(q, category);
      searchId = r.id;
      poll();
    } catch (e) {
      running = false;
      store.toast(`A busca falhou: ${(e as Error).message ?? e}`, "erro", 7000);
    }
  }

  async function poll() {
    if (searchId === null) return;
    try {
      const r = await qbt.search.results(searchId, 0, 1000);
      results = r.results;
      if (r.status === "Stopped") {
        running = false;
        return;
      }
    } catch {
      running = false;
      return;
    }
    timer = setTimeout(poll, 900);
  }

  async function stop() {
    if (timer) clearTimeout(timer);
    if (searchId !== null) {
      const id = searchId;
      searchId = null;
      try {
        await qbt.search.stop(id);
        await qbt.search.remove(id);
      } catch {
        /* já acabou */
      }
    }
    running = false;
  }

  onDestroy(() => {
    stop();
  });

  async function download(r: SearchResult) {
    await store.run("Adicionar", async () => {
      await qbt.addUrls([r.fileUrl], { category: addCategory });
      added = new Set([...added, r.fileUrl]);
      store.toast(`Adicionado: ${r.fileName}`, "ok", 2500);
    });
  }

  async function install() {
    const u = pluginUrl.trim();
    if (!u) return;
    await store.run("Instalar", () => qbt.search.install(u));
    pluginUrl = "";
    store.toast("Instalando… pode levar alguns segundos", "info");
    setTimeout(loadPlugins, 4000);
  }

  async function togglePlugin(p: SearchPlugin) {
    p.enabled = !p.enabled;
    await store.run("Plugin", () => qbt.search.enable([p.name], p.enabled));
  }

  const host = (u: string) => {
    try {
      return new URL(u).hostname.replace(/^www\./, "");
    } catch {
      return u;
    }
  };
</script>

<div class="view">
  <header>
    <h1>Buscar torrents</h1>
    <form
      class="bar-form"
      onsubmit={(e) => {
        e.preventDefault();
        start();
      }}
    >
      <div class="q">
        <Icon name="search" size={16} />
        <input class="field" placeholder="O que você procura?" bind:value={pattern} />
      </div>
      <select class="field cat" bind:value={category}>
        {#each CATS as [v, l]}<option value={v}>{l}</option>{/each}
      </select>
      {#if running}
        <button type="button" class="btn" onclick={stop}><Icon name="x" size={14} /> Parar</button>
      {:else}
        <button class="btn primary" disabled={!pattern.trim() || !enabledCount}>Buscar</button>
      {/if}
    </form>
    <div class="sub">
      <button class="link" onclick={() => (showPlugins = !showPlugins)}>
        <Icon name="globe" size={13} />
        {plugins === null ? "Carregando sites…" : `${enabledCount} de ${plugins.length} sites de busca ativos`}
        <Icon name="chevron" size={12} />
      </button>
      {#if results.length}
        <span class="sep"></span>
        <span class="num dim">{shown.length} resultados{running ? "…" : ""}</span>
        <span class="grow"></span>
        <label class="mini-opt">
          Mínimo de fontes
          <input class="field tiny num" type="number" min="0" bind:value={minSeeds} />
        </label>
        <label class="mini-opt">
          Ordenar
          <select class="field tiny" bind:value={sortKey}>
            <option value="nbSeeders">Fontes</option>
            <option value="fileSize">Tamanho</option>
            <option value="fileName">Nome</option>
          </select>
        </label>
        <label class="mini-opt">
          Baixar em
          <select class="field tiny" bind:value={addCategory}>
            <option value="">{store.settings.autoOrganize ? "Automática" : "Sem categoria"}</option>
            {#each Object.keys(store.categories) as c}<option value={c}>{c}</option>{/each}
          </select>
        </label>
      {/if}
    </div>
    {#if running}<div class="loading"><i></i></div>{/if}
  </header>

  {#if showPlugins || (plugins && !plugins.length)}
    <section class="plugins">
      {#if plugins && !plugins.length}
        <div class="noplug">
          <Icon name="info" size={18} />
          <div>
            <p><b>Nenhum site de busca instalado.</b> A busca do qBittorrent usa plugins em Python.</p>
            <p class="dim">
              Instale o Python (python.org, marcando “Add to PATH”), reabra o qBittorrent e cole aqui o link de um plugin (.py). A lista
              oficial de plugins fica na wiki do qBittorrent no GitHub, em “Unofficial search plugins”.
            </p>
            {#if pluginError}<p class="err">{pluginError}</p>{/if}
          </div>
        </div>
      {/if}
      {#each plugins ?? [] as p}
        <label class="plug">
          <input type="checkbox" checked={p.enabled} onchange={() => togglePlugin(p)} />
          <span class="pn">{p.fullName}</span>
          <span class="dim num">v{p.version}</span>
          <span class="grow"></span>
          <span class="dim">{host(p.url)}</span>
        </label>
      {/each}
      <div class="install">
        <input class="field" placeholder="Link de um plugin .py para instalar" bind:value={pluginUrl} />
        <button class="btn" onclick={install} disabled={!pluginUrl.trim()}>Instalar</button>
        {#if plugins?.length}
          <button class="btn ghost" onclick={() => store.run("Atualizar", () => qbt.search.update())}><Icon name="refresh" size={14} /> Atualizar</button>
        {/if}
      </div>
    </section>
  {/if}

  <div class="results scroll">
    {#each shown as r (r.fileUrl + r.fileName)}
      {@const isAdded = added.has(r.fileUrl)}
      <div class="res">
        <div class="rmain">
          <div class="rname" title={r.fileName}>{r.fileName}</div>
          <div class="rmeta">
            <span class="num">{bytes(r.fileSize)}</span>
            <span class="dim">·</span>
            <span>{host(r.siteUrl)}</span>
          </div>
        </div>
        <div class="seeds num" class:good={r.nbSeeders >= 20} class:bad={r.nbSeeders < 3}>
          <span>{r.nbSeeders < 0 ? "?" : r.nbSeeders}</span>
          <small>fontes</small>
        </div>
        <div class="leech num"><span>{r.nbLeechers < 0 ? "?" : r.nbLeechers}</span><small>pares</small></div>
        <div class="racts">
          {#if r.descrLink}
            <button class="icon-btn" title="Abrir página" onclick={() => openUrl(r.descrLink)}><Icon name="link" size={15} /></button>
          {/if}
          <button class="btn" class:done={isAdded} disabled={isAdded} onclick={() => download(r)}>
            <Icon name={isAdded ? "check" : "down"} size={14} />
            {isAdded ? "Adicionado" : "Baixar"}
          </button>
        </div>
      </div>
    {:else}
      {#if !running && pattern && searchId === null && plugins?.length}
        <div class="empty dim">Faça uma busca para ver resultados.</div>
      {:else if running}
        <div class="empty dim">Procurando nos sites…</div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  header {
    position: relative;
    padding: 14px 18px 12px;
    border-bottom: 1px solid var(--line);
  }
  h1 {
    margin: 0 0 12px;
    font-size: 17px;
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  .bar-form {
    display: flex;
    gap: 8px;
  }
  .q {
    position: relative;
    flex: 1;
    display: flex;
    align-items: center;
    color: var(--faint);
  }
  .q :global(svg) {
    position: absolute;
    left: 11px;
  }
  .q .field {
    height: 36px;
    padding-left: 36px;
    font-size: 14px;
    background: var(--panel);
  }
  .cat {
    width: 140px;
    height: 36px;
  }
  .bar-form .btn {
    height: 36px;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 10px;
    min-height: 26px;
    font-size: 12px;
    color: var(--dim);
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--dim);
  }
  .link:hover {
    color: var(--text);
  }
  .sep {
    width: 1px;
    height: 14px;
    background: var(--line-2);
  }
  .grow {
    flex: 1;
  }
  .dim {
    color: var(--faint);
  }
  .err {
    color: var(--err);
  }
  .mini-opt {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--faint);
  }
  .tiny {
    height: 26px;
    width: auto;
    font-size: 12px;
    padding: 0 6px;
  }
  input.tiny {
    width: 56px;
  }
  .loading {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    overflow: hidden;
  }
  .loading i {
    display: block;
    width: 30%;
    height: 100%;
    background: var(--accent);
    animation: slide 1.2s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  .plugins {
    padding: 12px 18px 14px;
    background: var(--panel);
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .noplug {
    display: flex;
    gap: 12px;
    color: var(--accent);
    padding-bottom: 8px;
  }
  .noplug p {
    margin: 0 0 6px;
    color: var(--text);
    max-width: 640px;
  }
  .noplug p.dim {
    color: var(--dim);
  }
  .plug {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    cursor: pointer;
  }
  .install {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .results {
    flex: 1;
    min-height: 0;
    padding: 4px 0 20px;
  }
  .res {
    display: grid;
    grid-template-columns: 1fr 64px 56px auto;
    gap: 16px;
    align-items: center;
    padding: 9px 18px;
    border-bottom: 1px solid var(--line);
  }
  .res:hover {
    background: #17181b;
  }
  .rmain {
    min-width: 0;
  }
  .rname {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rmeta {
    display: flex;
    gap: 6px;
    margin-top: 3px;
    color: var(--dim);
    font-size: 12px;
  }
  .seeds,
  .leech {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    line-height: 1.2;
  }
  .seeds small,
  .leech small {
    font-family: var(--sans);
    font-size: 10.5px;
    color: var(--faint);
  }
  .seeds.good span {
    color: var(--ok);
  }
  .seeds.bad span {
    color: var(--err);
  }
  .leech span {
    color: var(--dim);
  }
  .racts {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .racts .btn {
    height: 28px;
    width: 112px;
    justify-content: center;
  }
  .btn.done {
    color: var(--ok);
    opacity: 1;
  }
  .empty {
    padding: 60px 20px;
    text-align: center;
  }
</style>
