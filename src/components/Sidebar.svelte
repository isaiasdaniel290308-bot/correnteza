<script lang="ts">
  import { store, type Filter, type View } from "../lib/store.svelte";
  import { categoryColor } from "../lib/organize";
  import { qbt } from "../lib/api";
  import Icon from "./Icon.svelte";

  const nav: { id: View; label: string; icon: string }[] = [
    { id: "torrents", label: "Torrents", icon: "list" },
    { id: "busca", label: "Buscar", icon: "search" },
    { id: "stats", label: "Estatísticas", icon: "chart" },
    { id: "ajustes", label: "Ajustes", icon: "sliders" },
  ];

  const statuses: { value: Filter["value"]; label: string; color: string }[] = [
    { value: "todos", label: "Todos", color: "var(--faint)" },
    { value: "ativos", label: "Com tráfego", color: "var(--text)" },
    { value: "baixando", label: "Baixando", color: "var(--accent)" },
    { value: "semeando", label: "Semeando", color: "var(--up)" },
    { value: "concluido", label: "Concluídos", color: "var(--ok)" },
    { value: "pausado", label: "Pausados", color: "var(--dim)" },
    { value: "parado", label: "Sem fontes", color: "#8a7a5e" },
    { value: "fila", label: "Na fila", color: "#8a96a8" },
    { value: "metadados", label: "Buscando dados", color: "#a58fc4" },
    { value: "verificando", label: "Verificando", color: "#a58fc4" },
    { value: "erro", label: "Com erro", color: "var(--err)" },
  ];

  let newCat = $state<string | null>(null);

  const cats = $derived(Object.keys(store.categories).sort((a, b) => a.localeCompare(b, "pt-BR")));

  function pick(f: Filter) {
    store.filter = f;
    store.view = "torrents";
  }
  const isOn = (f: Filter) =>
    store.view === "torrents" && store.filter.kind === f.kind && store.filter.value === f.value;

  async function createCat() {
    const name = newCat?.trim();
    newCat = null;
    if (!name) return;
    await store.run("Criar categoria", () => qbt.createCategory(name));
  }
</script>

<aside class="scroll">
  <div class="brand">
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke-linecap="round" stroke-width="2.4">
      <path d="M4 8.5c2.7-2.5 5.3 2.5 8 0s5.3 2.5 8 0" stroke="var(--accent)" />
      <path d="M4 13c2.7-2.5 5.3 2.5 8 0s5.3 2.5 8 0" stroke="var(--accent)" opacity=".6" />
      <path d="M4 17.5c2.7-2.5 5.3 2.5 8 0s5.3 2.5 8 0" stroke="var(--accent)" opacity=".3" />
    </svg>
    <span>Correnteza</span>
  </div>

  <nav>
    {#each nav as n}
      <button class="item" class:on={store.view === n.id} onclick={() => (store.view = n.id)}>
        <Icon name={n.icon} size={16} />
        <span>{n.label}</span>
      </button>
    {/each}
  </nav>

  <section>
    <div class="label head">Status</div>
    {#each statuses as s}
      {@const count = store.counts.status[s.value as string] ?? 0}
      {#if count > 0 || s.value === "todos" || s.value === "baixando" || s.value === "semeando"}
        <button
          class="item small"
          class:on={isOn({ kind: "status", value: s.value } as Filter)}
          onclick={() => pick({ kind: "status", value: s.value } as Filter)}
        >
          <span class="dot" style:background={s.color}></span>
          <span class="grow">{s.label}</span>
          <span class="count num">{count}</span>
        </button>
      {/if}
    {/each}
  </section>

  <section>
    <div class="label head">
      <span>Categorias</span>
      <button class="icon-btn mini" title="Nova categoria" onclick={() => (newCat = "")}><Icon name="plus" size={14} /></button>
    </div>
    {#if newCat !== null}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="field newcat"
        placeholder="Nome e Enter"
        bind:value={newCat}
        autofocus
        onkeydown={(e) => {
          if (e.key === "Enter") createCat();
          if (e.key === "Escape") newCat = null;
        }}
        onblur={createCat}
      />
    {/if}
    {#each cats as c}
      <button
        class="item small"
        class:on={isOn({ kind: "category", value: c })}
        onclick={() => pick({ kind: "category", value: c })}
      >
        <span class="dot" style:background={categoryColor(c)}></span>
        <span class="grow ellipsis">{c}</span>
        <span class="count num">{store.counts.cat[c] ?? 0}</span>
      </button>
    {/each}
    {#if (store.counts.cat[""] ?? 0) > 0}
      <button
        class="item small"
        class:on={isOn({ kind: "category", value: "" })}
        onclick={() => pick({ kind: "category", value: "" })}
      >
        <span class="dot hollow"></span>
        <span class="grow muted">Sem categoria</span>
        <span class="count num">{store.counts.cat[""]}</span>
      </button>
    {/if}
  </section>

  {#if store.tags.length}
    <section>
      <div class="label head">Tags</div>
      <div class="tags">
        {#each store.tags as t}
          <button class="chip" class:on={isOn({ kind: "tag", value: t })} onclick={() => pick({ kind: "tag", value: t })}>
            {t}
            <span class="num">{store.counts.tag[t] ?? 0}</span>
          </button>
        {/each}
      </div>
    </section>
  {/if}
</aside>

<style>
  aside {
    grid-row: 1 / 2;
    background: var(--panel);
    border-right: 1px solid var(--line);
    padding: 14px 10px 20px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 8px 0;
    font-weight: 600;
    font-size: 14.5px;
    letter-spacing: -0.01em;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--r);
    color: var(--dim);
    text-align: left;
    width: 100%;
  }
  .item.small {
    height: 28px;
    gap: 10px;
  }
  .item:hover {
    background: var(--hover);
    color: var(--text);
  }
  .item.on {
    background: var(--raised);
    color: var(--text);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .muted {
    color: var(--faint);
  }
  .count {
    color: var(--faint);
    font-size: 11px;
  }
  .item.on .count {
    color: var(--dim);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 10px 6px;
    height: 22px;
  }
  .mini {
    width: 22px;
    height: 22px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .hollow {
    border: 1.5px solid var(--faint);
    background: none;
  }
  .newcat {
    height: 28px;
    margin-bottom: 4px;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 0 8px;
  }
  .chip {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--line-2);
    border-radius: 12px;
    color: var(--dim);
    font-size: 12px;
  }
  .chip:hover {
    color: var(--text);
  }
  .chip.on {
    border-color: var(--sel-line);
    color: var(--accent);
    background: var(--accent-soft);
  }
  .chip .num {
    font-size: 10.5px;
    color: var(--faint);
  }
</style>
