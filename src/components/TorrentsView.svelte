<script lang="ts">
  import { store, splitTags, type SortKey } from "../lib/store.svelte";
  import { qbt, sys, type Torrent } from "../lib/api";
  import { bytes, speed, eta, percent, ratio, statusOf, statusLabel, isPaused, relative } from "../lib/format";
  import { categoryColor } from "../lib/organize";
  import { watchBiggest } from "../lib/watch";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Modal from "./Modal.svelte";
  import DetailPanel from "./DetailPanel.svelte";

  const VIDEO_HINT = /\b(2160p|1080p|720p|480p|bluray|web-?dl|webrip|bdrip|x26[45]|hevc|S\d{1,2}E\d{1,3})\b|\.(mkv|mp4|avi|webm)$/i;
  const VIDEO_CATS = new Set(["Anime", "Séries", "Filmes"]);
  const looksVideo = (t: Torrent) => VIDEO_CATS.has(t.category) || VIDEO_HINT.test(t.name) || /^\[[^\]]+\]/.test(t.name);

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let confirmRemove = $state<string[] | null>(null);
  let deleteFiles = $state(false);
  let anchor: string | null = null;
  let listEl: HTMLDivElement | undefined = $state();

  const title = $derived.by(() => {
    const f = store.filter;
    if (f.kind === "category") return f.value || "Sem categoria";
    if (f.kind === "tag") return `#${f.value}`;
    const map: Record<string, string> = {
      todos: "Todos os torrents",
      ativos: "Com tráfego agora",
      baixando: "Baixando",
      semeando: "Semeando",
      concluido: "Concluídos",
      pausado: "Pausados",
      parado: "Sem fontes",
      fila: "Na fila",
      metadados: "Buscando dados",
      verificando: "Verificando",
      erro: "Com erro",
    };
    return map[f.value] ?? "Torrents";
  });

  const selSet = $derived(new Set(store.selected));

  function click(e: MouseEvent, t: Torrent) {
    const list = store.list;
    if (e.shiftKey && anchor) {
      const a = list.findIndex((x) => x.hash === anchor);
      const b = list.findIndex((x) => x.hash === t.hash);
      const [s, f] = a < b ? [a, b] : [b, a];
      store.selected = list.slice(s, f + 1).map((x) => x.hash);
    } else if (e.ctrlKey || e.metaKey) {
      store.selected = selSet.has(t.hash) ? store.selected.filter((h) => h !== t.hash) : [...store.selected, t.hash];
      anchor = t.hash;
    } else {
      store.selected = [t.hash];
      anchor = t.hash;
    }
    store.focused = t.hash;
  }

  function sortBy(key: SortKey) {
    if (store.sort.key === key) store.sort.desc = !store.sort.desc;
    else store.sort = { key, desc: key !== "name" };
    store.saveSort();
  }

  async function togglePause(t: Torrent) {
    await store.run("Ação", () => (isPaused(t.state) ? qbt.start([t.hash]) : qbt.stop([t.hash])));
  }

  function openMenu(e: MouseEvent, t: Torrent) {
    e.preventDefault();
    if (!selSet.has(t.hash)) {
      store.selected = [t.hash];
      anchor = t.hash;
    }
    store.focused = t.hash;
    const hs = store.targets();
    const many = hs.length > 1;
    const one = store.torrents[hs[0]];
    const anyPaused = hs.some((h) => isPaused(store.torrents[h]?.state ?? ""));
    const cats = Object.keys(store.categories).sort((a, b) => a.localeCompare(b, "pt-BR"));
    const items: MenuItem[] = [
      anyPaused
        ? { label: many ? `Retomar ${hs.length}` : "Retomar", icon: "play", run: () => store.run("Retomar", () => qbt.start(hs)) }
        : { label: many ? `Pausar ${hs.length}` : "Pausar", icon: "pause", run: () => store.run("Pausar", () => qbt.stop(hs)) },
      { label: "Forçar início", icon: "bolt", run: () => store.run("Forçar", () => qbt.setForceStart(hs, true)) },
      { sep: true },
      { label: "Assistir enquanto baixa", icon: "screen", disabled: many, run: () => store.run("Assistir", () => watchBiggest(hs[0])) },
      { label: "Abrir pasta", icon: "folder", disabled: many, run: () => sys.reveal(one.content_path || one.save_path) },
      { sep: true },
      {
        label: "Categoria",
        icon: "layers",
        submenu: [
          { label: "Sem categoria", checked: !many && !one.category, run: () => store.run("Categoria", () => qbt.setCategory(hs, "")) },
          { sep: true },
          ...cats.map((c) => ({
            label: c,
            color: categoryColor(c),
            checked: !many && one.category === c,
            run: () => store.run("Categoria", () => qbt.setCategory(hs, c)),
          })),
        ],
      },
      {
        label: "Tags",
        icon: "tag",
        submenu: store.tags.length
          ? store.tags.map((tg) => {
              const has = hs.every((h) => splitTags(store.torrents[h]?.tags).includes(tg));
              return {
                label: tg,
                checked: has,
                run: () => store.run("Tag", () => (has ? qbt.removeTags(hs, [tg]) : qbt.addTags(hs, [tg]))),
              };
            })
          : [{ label: "Crie tags em Ajustes", disabled: true }],
      },
      { sep: true },
      {
        label: "Download sequencial",
        icon: "arrowRight",
        checked: !many && one.seq_dl,
        run: () => store.run("Sequencial", () => qbt.toggleSequential(hs)),
      },
      { label: "Verificar arquivos", icon: "refresh", run: () => store.run("Verificar", () => qbt.recheck(hs)) },
      { label: "Reanunciar", icon: "globe", run: () => store.run("Reanunciar", () => qbt.reannounce(hs)) },
      {
        label: "Copiar link magnet",
        icon: "magnet",
        disabled: many,
        run: () => navigator.clipboard.writeText(one.magnet_uri).then(() => store.toast("Link copiado", "ok", 2000)),
      },
      { sep: true },
      { label: many ? `Remover ${hs.length}…` : "Remover…", icon: "trash", danger: true, hint: "Del", run: () => askRemove(hs) },
    ];
    menu = { x: e.clientX, y: e.clientY, items };
  }

  function askRemove(hs: string[]) {
    if (!hs.length) return;
    deleteFiles = false;
    confirmRemove = hs;
  }

  async function doRemove() {
    const hs = confirmRemove!;
    confirmRemove = null;
    await store.run("Remover", () => qbt.remove(hs, deleteFiles));
    store.toast(hs.length > 1 ? `${hs.length} torrents removidos` : "Torrent removido", "ok", 2500);
  }

  function onKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest("input, textarea, select") || confirmRemove || store.addOpen || store.player) return;
    if (e.key === "Delete") askRemove(store.targets());
    else if (e.key === "a" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      store.selected = store.list.map((t) => t.hash);
    } else if (e.key === "Escape") {
      store.selected = [];
      store.focused = null;
    } else if (e.key === " ") {
      e.preventDefault();
      const hs = store.targets();
      if (!hs.length) return;
      const paused = hs.some((h) => isPaused(store.torrents[h]?.state ?? ""));
      store.run("Ação", () => (paused ? qbt.start(hs) : qbt.stop(hs)));
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const list = store.list;
      const i = list.findIndex((t) => t.hash === store.focused);
      const n = Math.max(0, Math.min(list.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)));
      if (list[n]) {
        store.focused = list[n].hash;
        store.selected = [list[n].hash];
        anchor = list[n].hash;
        listEl?.querySelector(`[data-hash="${list[n].hash}"]`)?.scrollIntoView({ block: "nearest" });
      }
    }
  }

  const cols: { key: SortKey; label: string; cls: string }[] = [
    { key: "name", label: "Nome", cls: "c-name" },
    { key: "size", label: "Tamanho", cls: "c-size" },
    { key: "dlspeed", label: "Velocidade", cls: "c-speed" },
    { key: "eta", label: "Falta", cls: "c-eta" },
    { key: "ratio", label: "Ratio", cls: "c-ratio" },
  ];
</script>

<svelte:window onkeydown={onKey} />

<div class="wrap" class:with-detail={!!store.focusedTorrent}>
  <section class="listcol">
    <header class="top">
      <div class="title">
        <h1>{title}</h1>
        <span class="num total">{store.list.length}</span>
      </div>
      <div class="search">
        <Icon name="search" size={15} />
        <input class="field" placeholder="Filtrar por nome" bind:value={store.query} />
        {#if store.query}
          <button class="icon-btn clear" onclick={() => (store.query = "")} aria-label="Limpar"><Icon name="x" size={14} /></button>
        {/if}
      </div>
      <div class="spacer"></div>
      {#if store.selected.length > 1}
        <div class="bulk">
          <span>{store.selected.length} selecionados</span>
          <button class="icon-btn" title="Retomar" onclick={() => store.run("Retomar", () => qbt.start(store.selected))}><Icon name="play" /></button>
          <button class="icon-btn" title="Pausar" onclick={() => store.run("Pausar", () => qbt.stop(store.selected))}><Icon name="pause" /></button>
          <button class="icon-btn" title="Remover" onclick={() => askRemove(store.targets())}><Icon name="trash" /></button>
        </div>
      {/if}
      <button class="btn primary" onclick={() => (store.addOpen = {})}>
        <Icon name="plus" size={15} stroke={2} />
        Adicionar
      </button>
    </header>

    <div class="colhead" class:compact={store.settings.density === "compacta"}>
      {#each cols as c}
        <button class={c.cls} class:active={store.sort.key === c.key} onclick={() => sortBy(c.key)}>
          {c.label}
          {#if store.sort.key === c.key}<span class="arrow" class:asc={!store.sort.desc}><Icon name="chevron" size={12} /></span>{/if}
        </button>
      {/each}
      <button class="c-added" class:active={store.sort.key === "added_on"} onclick={() => sortBy("added_on")}>
        Adicionado
        {#if store.sort.key === "added_on"}<span class="arrow" class:asc={!store.sort.desc}><Icon name="chevron" size={12} /></span>{/if}
      </button>
    </div>

    <div class="list scroll" bind:this={listEl}>
      {#each store.list as t (t.hash)}
        {@const st = statusOf(t.state, t.progress)}
        {@const paused = isPaused(t.state)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div
          class="row st-{st}"
          class:sel={selSet.has(t.hash)}
          class:focus={store.focused === t.hash}
          class:compact={store.settings.density === "compacta"}
          data-hash={t.hash}
          onclick={(e) => click(e, t)}
          ondblclick={() => sys.reveal(t.content_path || t.save_path)}
          oncontextmenu={(e) => openMenu(e, t)}
        >
          <div class="c-name">
            <div class="line1">
              <span class="name ellipsis" title={t.name}>{t.name}</span>
              {#if t.category}
                <span class="cat" style:--c={categoryColor(t.category)}>{t.category}</span>
              {/if}
              {#each splitTags(t.tags).slice(0, 2) as tg}
                <span class="tagchip">#{tg}</span>
              {/each}
            </div>
            <div class="line2">
              <div class="bar"><i style:width="{t.progress * 100}%"></i></div>
              <span class="state">{statusLabel[st]}</span>
              <span class="pct num">{percent(t.progress)}</span>
            </div>
          </div>
          <div class="c-size num">
            {#if !t.size}
              <span class="dimmer">—</span>
            {:else if t.progress < 1}
              <span class="dimmer">{bytes(t.size - t.amount_left)} /</span>
            {/if}
            {#if t.size}{bytes(t.size)}{/if}
          </div>
          <div class="c-speed num">
            {#if t.dlspeed}<span class="dl">↓ {speed(t.dlspeed)}</span>{/if}
            {#if t.upspeed}<span class="ul">↑ {speed(t.upspeed)}</span>{/if}
            {#if !t.dlspeed && !t.upspeed}<span class="dimmer">—</span>{/if}
          </div>
          <div class="c-eta num">
            {#if t.progress < 1 && !paused}{eta(t.eta)}{:else}<span class="dimmer">—</span>{/if}
            <span class="peers" title="fontes conectadas (total) · pares">
              <Icon name="users" size={12} />
              {t.num_seeds}<span class="dimmer">({t.num_complete})</span> · {t.num_leechs}
            </span>
          </div>
          <div class="c-ratio num">{ratio(t.ratio)}</div>
          <div class="c-added">
            <span class="dimmer">{relative(t.added_on)}</span>
            <div class="actions">
              {#if looksVideo(t)}
                <button class="icon-btn" title="Assistir enquanto baixa" onclick={(e) => { e.stopPropagation(); store.run("Assistir", () => watchBiggest(t.hash)); }}>
                  <Icon name="screen" size={16} />
                </button>
              {/if}
              <button class="icon-btn" title={paused ? "Retomar" : "Pausar"} onclick={(e) => { e.stopPropagation(); togglePause(t); }}>
                <Icon name={paused ? "play" : "pause"} size={15} />
              </button>
              <button class="icon-btn" title="Mais" onclick={(e) => { e.stopPropagation(); openMenu(e, t); }}>
                <Icon name="more" size={18} stroke={2.6} />
              </button>
            </div>
          </div>
        </div>
      {:else}
        <div class="empty">
          {#if Object.keys(store.torrents).length === 0}
            <Icon name="magnet" size={34} stroke={1.3} />
            <p>Nenhum torrent ainda.</p>
            <p class="dimmer">Cole um link magnet com <kbd>Ctrl</kbd> <kbd>V</kbd>, arraste um arquivo .torrent para a janela ou use Buscar.</p>
          {:else}
            <p>Nada aqui com esse filtro.</p>
          {/if}
        </div>
      {/each}
    </div>
  </section>

  {#if store.focusedTorrent}
    <DetailPanel torrent={store.focusedTorrent} />
  {/if}
</div>

{#if menu}
  <Menu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

{#if confirmRemove}
  {@const n = confirmRemove.length}
  <Modal title={n > 1 ? `Remover ${n} torrents?` : "Remover torrent?"} width={460} onclose={() => (confirmRemove = null)}>
    {#if n === 1}
      <p class="rm-name">{store.torrents[confirmRemove[0]]?.name}</p>
    {/if}
    <label class="check">
      <input type="checkbox" bind:checked={deleteFiles} />
      Apagar também os arquivos baixados do disco
    </label>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (confirmRemove = null)}>Cancelar</button>
      <button class="btn danger" onclick={doRemove}>{deleteFiles ? "Remover e apagar" : "Remover da lista"}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr;
  }
  .wrap.with-detail {
    grid-template-columns: 1fr 400px;
  }
  .listcol {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 18px 12px;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 9px;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    letter-spacing: -0.015em;
    white-space: nowrap;
  }
  .total {
    color: var(--faint);
  }
  .search {
    position: relative;
    display: flex;
    align-items: center;
    width: 260px;
    color: var(--faint);
  }
  .search :global(svg) {
    position: absolute;
    left: 10px;
  }
  .search .field {
    padding-left: 32px;
    background: var(--panel);
  }
  .search .clear {
    position: absolute;
    right: 2px;
    width: 26px;
    height: 26px;
  }
  .spacer {
    flex: 1;
  }
  .bulk {
    display: flex;
    align-items: center;
    gap: 2px;
    color: var(--dim);
    font-size: 12px;
    padding-right: 6px;
    border-right: 1px solid var(--line-2);
  }
  .bulk span {
    margin-right: 6px;
  }

  /* colunas */
  .colhead,
  .row {
    display: grid;
    grid-template-columns: minmax(220px, 1fr) 132px 108px 92px 54px 112px;
    column-gap: 14px;
    align-items: center;
    padding: 0 18px;
  }
  .with-detail .colhead,
  .with-detail .row {
    grid-template-columns: minmax(200px, 1fr) 112px 104px 86px;
  }
  .with-detail .row .c-ratio,
  .with-detail .row .c-added,
  .with-detail .colhead .c-ratio,
  .with-detail .colhead .c-added {
    display: none;
  }
  .colhead {
    height: 30px;
    border-bottom: 1px solid var(--line);
  }
  .colhead button {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 3px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--faint);
    height: 100%;
  }
  .colhead button:hover,
  .colhead button.active {
    color: var(--dim);
  }
  .arrow {
    display: inline-flex;
  }
  .arrow.asc {
    transform: rotate(180deg);
  }
  .colhead .c-size,
  .colhead .c-speed,
  .colhead .c-eta,
  .colhead .c-ratio,
  .colhead .c-added {
    justify-content: flex-end;
  }
  .row .c-ratio {
    text-align: right;
  }

  .list {
    flex: 1;
    min-height: 0;
    padding-bottom: 20px;
  }
  .row {
    position: relative;
    height: 56px;
    border-bottom: 1px solid var(--line);
    cursor: default;
    content-visibility: auto;
    contain-intrinsic-size: auto 56px;
  }
  .row.compact {
    height: 40px;
    contain-intrinsic-size: auto 40px;
  }
  .row:hover {
    background: #17181b;
  }
  .row.sel {
    background: var(--sel);
  }
  .row.focus::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--accent);
  }
  .row .c-name {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .compact.row .c-name {
    gap: 4px;
  }
  .line1 {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .name {
    font-weight: 500;
    min-width: 0;
  }
  .cat {
    flex: none;
    font-size: 11px;
    padding: 0 7px;
    height: 18px;
    line-height: 18px;
    border-radius: 4px;
    color: var(--c);
    background: color-mix(in srgb, var(--c) 14%, transparent);
  }
  .tagchip {
    flex: none;
    font-size: 11px;
    color: var(--faint);
  }
  .line2 {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .line2 .bar {
    flex: 1;
    max-width: 340px;
  }
  .state {
    font-size: 11.5px;
    color: var(--dim);
    white-space: nowrap;
  }
  .pct {
    font-size: 11px;
    color: var(--faint);
  }
  .compact .line2 .state {
    display: none;
  }

  /* cores por estado */
  .st-semeando .bar > i,
  .st-concluido .bar > i {
    background: var(--ok);
  }
  .st-semeando .state {
    color: var(--up);
  }
  .st-baixando .state {
    color: var(--accent);
  }
  .st-pausado .bar > i,
  .st-fila .bar > i {
    background: #6b6a64;
  }
  .st-erro .bar > i {
    background: var(--err);
  }
  .st-erro .state {
    color: var(--err);
  }
  .st-parado .bar > i {
    background: #9c7d4c;
  }
  .st-pausado .name,
  .st-fila .name {
    color: var(--dim);
  }

  .row .c-size {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
    white-space: nowrap;
  }
  .row .c-speed {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    font-size: 11.5px;
  }
  .dl {
    color: var(--accent);
  }
  .ul {
    color: var(--up);
  }
  .compact .c-speed {
    flex-direction: row;
    gap: 8px;
  }
  .row .c-eta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
  }
  .peers {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--faint);
  }
  .compact .peers {
    display: none;
  }
  .dimmer {
    color: var(--faint);
  }
  .row .c-added {
    position: relative;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    font-size: 12px;
  }
  .actions {
    position: absolute;
    right: -6px;
    display: none;
    gap: 2px;
    padding-left: 18px;
    background: linear-gradient(to right, transparent, #17181b 16px);
  }
  .row.sel .actions {
    background: linear-gradient(to right, transparent, #1d1c19 16px);
  }
  .row:hover .actions {
    display: flex;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 2px;
    padding: 80px 20px;
    color: var(--dim);
  }
  .empty p {
    margin: 6px 0 0;
    max-width: 420px;
  }
  .empty :global(svg) {
    color: var(--faint);
    margin-bottom: 8px;
  }
  .rm-name {
    margin: 0 0 16px;
    padding: 10px 12px;
    background: var(--bg);
    border-radius: var(--r);
    color: var(--dim);
    word-break: break-word;
  }
</style>
