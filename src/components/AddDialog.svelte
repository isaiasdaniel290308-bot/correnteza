<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { qbt, isTauri } from "../lib/api";
  import { categoryColor } from "../lib/organize";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  const init = store.addOpen ?? {};
  let urls = $state(init.urls ?? "");
  let files = $state<string[]>(init.files ?? []);
  let category = $state(store.filter.kind === "category" ? store.filter.value : "");
  let savepath = $state("");
  let paused = $state(false);
  let sequential = $state(false);
  let busy = $state(false);

  const cats = $derived(Object.keys(store.categories).sort((a, b) => a.localeCompare(b, "pt-BR")));
  const linkCount = $derived(urls.split(/\s+/).filter((u) => /^(magnet:|https?:|bc:\/\/)/i.test(u) || /^[a-f0-9]{40}$/i.test(u)).length);
  const total = $derived(linkCount + files.length);
  const catPath = $derived(category ? store.categories[category]?.savePath : "");

  async function pickFiles() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ multiple: true, filters: [{ name: "Torrent", extensions: ["torrent"] }] });
    if (!r) return;
    const arr = Array.isArray(r) ? r : [r];
    files = [...new Set([...files, ...arr.map(String)])];
  }

  async function submit() {
    if (!total) return;
    busy = true;
    if (store.conn !== "ok" && !(await store.waitReady())) {
      busy = false;
      store.toast("O qBittorrent ainda não respondeu. Tente de novo em instantes.", "erro", 6000);
      return;
    }
    const opts = { category, savepath: savepath.trim(), paused, sequential, firstLast: sequential };
    try {
      const list = urls
        .split(/\s+/)
        .map((u) => u.trim())
        .filter(Boolean);
      if (list.length) await qbt.addUrls(list, opts);
      if (files.length) await qbt.addFiles(files, opts);
      store.toast(total > 1 ? `${total} torrents adicionados` : "Torrent adicionado", "ok", 2500);
      store.addOpen = null;
    } catch (e) {
      store.toast(`Não deu pra adicionar: ${(e as Error).message ?? e}`, "erro", 7000);
    } finally {
      busy = false;
    }
  }

  const fileName = (p: string) => p.split(/[/\\]/).pop();
</script>

<Modal title="Adicionar torrents" width={560} onclose={() => (store.addOpen = null)}>
  <div class="stack">
    <label class="blk">
      <span class="lbl">Links magnet ou URLs, um por linha</span>
      <!-- svelte-ignore a11y_autofocus -->
      <textarea class="field" rows="4" bind:value={urls} placeholder="magnet:?xt=urn:btih:…" autofocus={!files.length}></textarea>
    </label>

    {#if isTauri}
      <div class="blk">
        <div class="files-head">
          <span class="lbl">Arquivos .torrent</span>
          <button class="btn ghost small" onclick={pickFiles}><Icon name="file" size={14} /> Escolher</button>
        </div>
        {#each files as f}
          <div class="file">
            <Icon name="file" size={14} />
            <span class="ellipsis">{fileName(f)}</span>
            <button class="icon-btn mini" onclick={() => (files = files.filter((x) => x !== f))} aria-label="Tirar"><Icon name="x" size={13} /></button>
          </div>
        {:else}
          <div class="hint">Você também pode arrastar arquivos .torrent para a janela.</div>
        {/each}
      </div>
    {/if}

    <div class="grid">
      <label class="blk">
        <span class="lbl">Categoria</span>
        <select class="field" bind:value={category}>
          <option value="">{store.settings.autoOrganize ? "Automática (pelo conteúdo)" : "Sem categoria"}</option>
          {#each cats as c}<option value={c}>{c}</option>{/each}
        </select>
      </label>
      <label class="blk">
        <span class="lbl">Salvar em</span>
        <input class="field" bind:value={savepath} placeholder={catPath || "Pasta padrão do qBittorrent"} />
      </label>
    </div>
    {#if category}
      <div class="catline"><span class="dot" style:background={categoryColor(category)}></span> {catPath ? `Vai para ${catPath}` : "Usa a pasta padrão"}</div>
    {/if}

    <div class="opts">
      <label class="check"><input type="checkbox" bind:checked={sequential} /> Baixar em ordem (para assistir enquanto baixa)</label>
      <label class="check"><input type="checkbox" bind:checked={paused} /> Adicionar pausado</label>
    </div>
  </div>

  {#snippet footer()}
    <button class="btn ghost" onclick={() => (store.addOpen = null)}>Cancelar</button>
    <button class="btn primary" disabled={!total || busy} onclick={submit}>
      {busy ? (store.conn === "ok" ? "Adicionando…" : "Esperando o qBittorrent…") : total > 1 ? `Adicionar ${total}` : "Adicionar"}
    </button>
  {/snippet}
</Modal>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .blk {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lbl {
    font-size: 12px;
    color: var(--dim);
  }
  .files-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .small {
    height: 26px;
    padding: 0 8px;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 4px 0 10px;
    background: var(--bg);
    border-radius: var(--r);
    color: var(--dim);
  }
  .file .ellipsis {
    flex: 1;
    min-width: 0;
    color: var(--text);
  }
  .mini {
    width: 24px;
    height: 24px;
  }
  .hint {
    font-size: 12px;
    color: var(--faint);
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1.3fr;
    gap: 12px;
  }
  .catline {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--faint);
    margin-top: -8px;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
</style>
