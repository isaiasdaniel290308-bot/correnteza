<script lang="ts">
  import { store, setHiddenQbt } from "../lib/store.svelte";
  import { qbt, isTauri, sys, type AssocStatus } from "../lib/api";
  import { categoryColor, KINDS } from "../lib/organize";
  import Icon from "./Icon.svelte";

  const save = () => store.saveSettings();

  let organizing = $state(false);
  let newTag = $state("");
  let paths = $state<Record<string, string>>({});
  let dlLimit = $state(Math.round((store.server.dl_rate_limit ?? 0) / 1024));
  let upLimit = $state(Math.round((store.server.up_rate_limit ?? 0) / 1024));

  let assoc = $state<AssocStatus | null>(null);
  let assocBusy = $state(false);
  $effect(() => {
    sys.assocStatus().then((a) => (assoc = a));
  });

  const isDefault = $derived(assoc?.magnet === "correnteza" && assoc?.torrent === "correnteza");

  async function makeDefault() {
    assocBusy = true;
    try {
      assoc = await sys.assocRegister();
      if (assoc.magnet === "correnteza" && assoc.torrent === "correnteza") {
        store.toast("Pronto: links magnet e arquivos .torrent abrem no Correnteza", "ok");
      } else {
        store.toast("Falta só confirmar no Windows: escolha o Correnteza na tela que abriu", "info", 9000);
        await sys.assocOpenSettings();
      }
    } catch (e) {
      store.toast(`Não deu: ${e}`, "erro", 7000);
    } finally {
      assocBusy = false;
    }
  }

  const ownerText = (kind: "magnet" | "torrent") => {
    if (!assoc) return "…";
    const st = assoc[kind];
    if (st === "correnteza") return "Correnteza";
    const owner = kind === "magnet" ? assoc.magnetOwner : assoc.torrentOwner;
    return st === "outro" ? owner || "outro programa" : "nenhum programa";
  };

  const cats = $derived(Object.values(store.categories).sort((a, b) => a.name.localeCompare(b.name, "pt-BR")));
  const missingKinds = $derived(KINDS.filter((k) => !store.categories[k.id]));

  async function organizeNow() {
    organizing = true;
    const n = await store.organizeExisting();
    organizing = false;
    store.toast(n ? `${n} torrents organizados` : "Nada para organizar", n ? "ok" : "info");
  }

  async function createKinds() {
    for (const k of missingKinds) await store.run("Categoria", () => qbt.createCategory(k.id));
  }

  async function savePath(name: string) {
    const p = paths[name];
    if (p === undefined) return;
    await store.run("Pasta", () => qbt.editCategory(name, p.trim()));
    delete paths[name];
    store.toast(`Pasta de ${name} atualizada`, "ok", 2000);
  }

  async function pickFolder(name: string) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ directory: true });
    if (typeof r === "string") {
      paths[name] = r;
      await savePath(name);
    }
  }

  async function pickExe(field: "player" | "qbtPath" | "lampiaoPath") {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ filters: [{ name: "Programa", extensions: ["exe"] }] });
    if (typeof r === "string") {
      store.settings[field] = r;
      save();
    }
  }

  async function addTag() {
    const t = newTag.trim();
    if (!t) return;
    newTag = "";
    await store.run("Tag", () => qbt.createTags([t]));
  }

  async function applyLimits() {
    await store.run("Limite", async () => {
      await qbt.setDlLimit(Math.max(0, dlLimit) * 1024);
      await qbt.setUpLimit(Math.max(0, upLimit) * 1024);
    });
    store.toast("Limites aplicados", "ok", 2000);
  }
</script>

<div class="view scroll">
  <header><h1>Ajustes</h1></header>

  <div class="sections">
    <section>
      <h2>Organização</h2>
      <label class="row check">
        <input type="checkbox" bind:checked={store.settings.autoOrganize} onchange={save} />
        <div>
          <div>Organizar novos torrents sozinho</div>
          <div class="help">Olha o nome e os arquivos e coloca em Anime, Séries, Filmes, Jogos, Música, Leitura ou Programas. Torrents que você já tinha não são mexidos.</div>
        </div>
      </label>
      <div class="btns">
        <button class="btn" onclick={organizeNow} disabled={organizing}>
          <Icon name="wand" size={15} />
          {organizing ? "Organizando…" : "Organizar os que estão sem categoria"}
        </button>
        {#if missingKinds.length}
          <button class="btn ghost" onclick={createKinds}><Icon name="plus" size={14} /> Criar categorias padrão</button>
        {/if}
      </div>

      <h3>Categorias e pastas</h3>
      <p class="help">Com uma pasta definida, os torrents da categoria vão para lá automaticamente.</p>
      <div class="cats">
        {#each cats as c (c.name)}
          <div class="cat">
            <span class="dot" style:background={categoryColor(c.name)}></span>
            <span class="cn ellipsis">{c.name}</span>
            <input
              class="field"
              placeholder="Pasta padrão"
              value={paths[c.name] ?? c.savePath}
              oninput={(e) => (paths[c.name] = (e.currentTarget as HTMLInputElement).value)}
              onkeydown={(e) => e.key === "Enter" && savePath(c.name)}
              onblur={() => savePath(c.name)}
            />
            {#if isTauri}
              <button class="icon-btn" title="Escolher pasta" onclick={() => pickFolder(c.name)}><Icon name="folder" size={15} /></button>
            {/if}
            <button class="icon-btn" title="Apagar categoria" onclick={() => store.run("Apagar", () => qbt.removeCategories([c.name]))}>
              <Icon name="trash" size={15} />
            </button>
          </div>
        {:else}
          <div class="help">Nenhuma categoria ainda.</div>
        {/each}
      </div>

      <h3>Tags</h3>
      <div class="tags">
        {#each store.tags as t}
          <span class="tag">
            {t}
            <button onclick={() => store.run("Tag", () => qbt.deleteTags([t]))} aria-label="Apagar tag"><Icon name="x" size={12} /></button>
          </span>
        {/each}
        <input class="field tagin" placeholder="Nova tag e Enter" bind:value={newTag} onkeydown={(e) => e.key === "Enter" && addTag()} />
      </div>
    </section>

    {#if isTauri}
      <section id="abrir-torrents">
        <h2>Abrir torrents pelo Correnteza</h2>
        <p class="help">Clicar num link magnet no navegador ou num arquivo .torrent abre o Correnteza, mesmo se ele estiver fechado.</p>
        <div class="assoc">
          <div><span class="dot" class:on={assoc?.magnet === "correnteza"}></span>Links magnet: <b>{ownerText("magnet")}</b></div>
          <div><span class="dot" class:on={assoc?.torrent === "correnteza"}></span>Arquivos .torrent: <b>{ownerText("torrent")}</b></div>
        </div>
        {#if !isDefault}
          <div class="btns">
            <button class="btn primary" onclick={makeDefault} disabled={assocBusy}>Abrir tudo no Correnteza</button>
            <button class="btn ghost" onclick={() => sys.assocOpenSettings()}>Configurações do Windows</button>
          </div>
          <p class="help">Se outro programa já estava escolhido, o Windows pede para você confirmar: na tela que abrir, escolha o Correnteza para "MAGNET" e ".torrent".</p>
        {/if}
        <label class="row check">
          <input type="checkbox" bind:checked={store.settings.addDirect} onchange={save} />
          <div>
            <div>Adicionar direto, sem perguntar</div>
            <div class="help">O torrent começa a baixar na pasta padrão e já entra na organização automática. Desligado, aparece a janela de adicionar para escolher pasta e categoria.</div>
          </div>
        </label>
      </section>
    {/if}

    <section>
      <h2>Assistir enquanto baixa</h2>
      <div class="seg">
        <span>Onde assistir</span>
        <div class="segbtns">
          <button class:on={store.settings.playerMode === "lampiao"} onclick={() => { store.settings.playerMode = "lampiao"; save(); }}>Lampião</button>
          <button class:on={store.settings.playerMode === "mpv"} onclick={() => { store.settings.playerMode = "mpv"; save(); }}>MPV</button>
        </div>
      </div>
      <p class="help">O Lampião é o player baseado no VLC com ambient light. Enquanto o arquivo baixa, ele assiste pelo Correnteza e espera as partes que faltam.</p>
      {#if isTauri}
        <label class="col">
          <span>Lampião</span>
          <div class="inline">
            <input class="field" bind:value={store.settings.lampiaoPath} onchange={save} placeholder="lampiao.exe" />
            <button class="btn" onclick={() => pickExe("lampiaoPath")}>Procurar</button>
          </div>
        </label>
        <label class="col">
          <span>MPV</span>
          <div class="inline">
            <input class="field" bind:value={store.settings.player} onchange={save} placeholder="mpv.exe (vazio = player padrão do Windows)" />
            <button class="btn" onclick={() => pickExe("player")}>Procurar</button>
          </div>
        </label>
      {/if}
      <label class="col">
        <span>Quanto carregar antes de abrir</span>
        <div class="inline short">
          <input class="field num" type="number" min="5" max="500" bind:value={store.settings.bufferMB} onchange={save} />
          <span class="unit">MB</span>
        </div>
        <span class="help">Liga o download em ordem, dá prioridade máxima ao arquivo e abre o player quando esse pedaço do começo estiver pronto. Mais MB = menos travadas no começo.</span>
      </label>
    </section>

    <section>
      <h2>Velocidade</h2>
      <div class="limits">
        <label class="col">
          <span>Limite de download</span>
          <div class="inline short"><input class="field num" type="number" min="0" bind:value={dlLimit} /><span class="unit">KB/s</span></div>
        </label>
        <label class="col">
          <span>Limite de upload</span>
          <div class="inline short"><input class="field num" type="number" min="0" bind:value={upLimit} /><span class="unit">KB/s</span></div>
        </label>
        <button class="btn" onclick={applyLimits}>Aplicar</button>
      </div>
      <p class="help">0 = sem limite. O botão “Limite” na barra de baixo liga os limites alternativos que você configurou no qBittorrent.</p>
    </section>

    <section>
      <h2>Aparência e janela</h2>
      <div class="seg">
        <span>Densidade da lista</span>
        <div class="segbtns">
          <button class:on={store.settings.density === "confortavel"} onclick={() => { store.settings.density = "confortavel"; save(); }}>Confortável</button>
          <button class:on={store.settings.density === "compacta"} onclick={() => { store.settings.density = "compacta"; save(); }}>Compacta</button>
        </div>
      </div>
      <label class="row check"><input type="checkbox" bind:checked={store.settings.notifyDone} onchange={save} /> Avisar quando um download terminar</label>
      {#if isTauri}
        <label class="row check"><input type="checkbox" bind:checked={store.settings.closeToTray} onchange={save} /> Fechar a janela deixa o app na bandeja</label>
      {/if}
    </section>

    <section>
      <h2>Conexão</h2>
      <div class="grid2">
        <label class="col wide"><span>Endereço da interface web</span><input class="field" bind:value={store.settings.url} /></label>
        <label class="col"><span>Usuário</span><input class="field" bind:value={store.settings.username} /></label>
        <label class="col"><span>Senha</span><input class="field" type="password" bind:value={store.settings.password} /></label>
      </div>
      {#if isTauri}
        <label class="col">
          <span>Programa do qBittorrent</span>
          <div class="inline">
            <input class="field" bind:value={store.settings.qbtPath} />
            <button class="btn" onclick={() => pickExe("qbtPath")}>Procurar</button>
          </div>
        </label>
        <label class="row check">
          <input type="checkbox" checked={store.settings.hiddenQbt} onchange={(e) => setHiddenQbt((e.currentTarget as HTMLInputElement).checked)} />
          <div>
            <div>Deixar o qBittorrent escondido</div>
            <div class="help">O Correnteza abre o qBittorrent sem janela nem ícone na bandeja e fecha ele quando você sai pelo menu da bandeja. Desligando, ele volta a abrir com a janela normal.</div>
          </div>
        </label>
        {#if !store.settings.hiddenQbt}
          <label class="row check"><input type="checkbox" bind:checked={store.settings.autoLaunch} /> Abrir o qBittorrent junto se ele estiver fechado</label>
        {/if}
      {/if}
      <div class="btns">
        <button class="btn" onclick={() => { save(); store.start(); }}><Icon name="refresh" size={14} /> Salvar e reconectar</button>
        <span class="help">Conectado ao qBittorrent {store.version.app} (API {store.version.api})</span>
      </div>
    </section>
  </div>
</div>

<style>
  .view {
    flex: 1;
    min-height: 0;
  }
  header {
    padding: 14px 24px 0;
  }
  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  .sections {
    max-width: 760px;
    padding: 0 24px 40px;
  }
  section {
    padding: 22px 0;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h2 {
    margin: 0 0 2px;
    font-size: 14px;
    font-weight: 600;
  }
  h3 {
    margin: 12px 0 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--dim);
  }
  .help {
    font-size: 12px;
    color: var(--faint);
    margin: 0;
    line-height: 1.5;
  }
  .row {
    align-items: flex-start;
  }
  .row input {
    margin-top: 3px;
  }
  .btns {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .cats {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cat {
    display: grid;
    grid-template-columns: 10px 120px 1fr auto auto;
    gap: 10px;
    align-items: center;
  }
  .cn {
    font-weight: 500;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 4px 0 10px;
    border: 1px solid var(--line-2);
    border-radius: 13px;
    color: var(--dim);
  }
  .tag button {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    color: var(--faint);
  }
  .tag button:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tagin {
    width: 170px;
    height: 26px;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .col > span:first-child {
    font-size: 12px;
    color: var(--dim);
  }
  .inline {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .inline.short .field {
    width: 110px;
  }
  .unit {
    color: var(--faint);
    font-size: 12px;
  }
  .limits {
    display: flex;
    gap: 22px;
    align-items: flex-end;
  }
  .grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .grid2 .wide {
    grid-column: 1 / -1;
  }
  .assoc {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--dim);
  }
  .assoc b {
    color: var(--text);
    font-weight: 500;
  }
  .assoc .dot {
    display: inline-block;
    margin-right: 8px;
    background: var(--faint);
  }
  .assoc .dot.on {
    background: var(--ok);
  }
  .seg {
    display: flex;
    align-items: center;
    justify-content: space-between;
    max-width: 420px;
  }
  .segbtns {
    display: flex;
    padding: 2px;
    background: var(--bg);
    border: 1px solid var(--line-2);
    border-radius: 7px;
  }
  .segbtns button {
    height: 26px;
    padding: 0 12px;
    border-radius: 5px;
    color: var(--dim);
  }
  .segbtns button.on {
    background: var(--raised);
    color: var(--text);
  }
</style>
