<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { isTauri, openUrl } from "../lib/api";

  let showForm = $state(false);

  const noQbt = $derived(store.connError === "semqbt");
  const hidden = $derived(isTauri && store.settings.hiddenQbt);

  async function pickQbt() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ filters: [{ name: "qBittorrent", extensions: ["exe"] }] });
    if (typeof r === "string") {
      store.settings.qbtPath = r;
      save();
    }
  }

  function save() {
    store.saveSettings();
    store.start();
  }
</script>

<div class="screen">
  <div class="card">
    <svg width="44" height="44" viewBox="0 0 24 24" fill="none" stroke-linecap="round" stroke-width="2.2">
      <path d="M4 8.5c2.7-2.5 5.3 2.5 8 0s5.3 2.5 8 0" stroke="var(--accent)" />
      <path d="M4 13c2.7-2.5 5.3 2.5 8 0s5.3 2.5 8 0" stroke="var(--accent)" opacity=".6" />
      <path d="M4 17.5c2.7-2.5 5.3 2.5 8 0s5.3 2.5 8 0" stroke="var(--accent)" opacity=".3" />
    </svg>

    {#if noQbt}
      <h1>Falta o qBittorrent</h1>
      <p class="dim">O Correnteza usa o qBittorrent por trás, escondido. Instale ele uma vez e pronto: você não vai precisar abrir.</p>
      <div class="form">
        <button class="btn primary wide" onclick={() => openUrl("https://www.qbittorrent.org/download")}>Baixar o qBittorrent</button>
        <button class="btn wide" onclick={pickQbt}>Já tenho: escolher o qbittorrent.exe</button>
        <button class="btn ghost wide" onclick={save}>Tentar de novo</button>
      </div>
    {:else if store.conn === "conectando" && !showForm}
      <h1>{hidden ? "Ligando o motor de downloads" : "Conectando ao qBittorrent"}</h1>
      <p class="dim">{store.connError || store.settings.url}</p>
      <div class="pulse"><i></i></div>
      <button class="btn ghost" onclick={() => (showForm = true)}>Mudar conexão</button>
    {:else}
      <h1>{store.conn === "erro" ? "Não consegui conectar" : "Conectar ao qBittorrent"}</h1>
      {#if store.connError}<p class="err">{store.connError}</p>{/if}

      <div class="form">
        <label>
          <span>Endereço da interface web</span>
          <input class="field" bind:value={store.settings.url} placeholder="http://127.0.0.1:8080" />
        </label>
        <div class="two">
          <label>
            <span>Usuário</span>
            <input class="field" bind:value={store.settings.username} />
          </label>
          <label>
            <span>Senha</span>
            <input class="field" type="password" bind:value={store.settings.password} />
          </label>
        </div>
        {#if isTauri}
          <label>
            <span>Programa do qBittorrent (para abrir sozinho)</span>
            <input class="field" bind:value={store.settings.qbtPath} placeholder="C:\Program Files\qBittorrent\qbittorrent.exe" />
          </label>
        {/if}
        <button class="btn primary wide" onclick={save}>Conectar</button>
      </div>

      {#if !hidden}
      <details>
        <summary>Primeira vez? Como ligar a interface web</summary>
        <ol>
          <li>Abra o qBittorrent e vá em <b>Ferramentas → Opções → Interface Web</b>.</li>
          <li>Marque <b>Interface de usuário Web (Controle remoto)</b>, porta <b>8080</b>.</li>
          <li>Em autenticação, defina usuário e senha, ou marque <b>Ignorar autenticação para clientes no localhost</b>.</li>
          <li>Em <b>Comportamento</b>, ligue <b>Fechar para a área de notificação</b> e <b>Iniciar minimizado</b> para ele ficar escondido.</li>
        </ol>
      </details>
      {/if}
    {/if}
  </div>
</div>

<style>
  .screen {
    height: 100%;
    display: grid;
    place-items: center;
    background: var(--bg);
  }
  .card {
    width: 440px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
  }
  h1 {
    font-size: 19px;
    font-weight: 600;
    margin: 16px 0 6px;
    letter-spacing: -0.015em;
  }
  .dim {
    color: var(--faint);
    margin: 0 0 20px;
  }
  .err {
    color: var(--err);
    margin: 4px 0 0;
    max-width: 400px;
  }
  .pulse {
    width: 160px;
    height: 3px;
    border-radius: 2px;
    background: var(--line-2);
    overflow: hidden;
    margin-bottom: 26px;
  }
  .pulse i {
    display: block;
    width: 40%;
    height: 100%;
    background: var(--accent);
    animation: slide 1.1s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(250%);
    }
  }
  .form {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 22px;
    text-align: left;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  label span {
    font-size: 12px;
    color: var(--dim);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .wide {
    justify-content: center;
    height: 34px;
    margin-top: 4px;
  }
  details {
    margin-top: 22px;
    text-align: left;
    width: 100%;
    color: var(--dim);
  }
  summary {
    cursor: pointer;
    color: var(--dim);
  }
  ol {
    padding-left: 18px;
    line-height: 1.6;
  }
  b {
    color: var(--text);
    font-weight: 500;
  }
</style>
