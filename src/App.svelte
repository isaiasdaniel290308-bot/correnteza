<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "./lib/store.svelte";
  import { qbt, isTauri } from "./lib/api";
  import Sidebar from "./components/Sidebar.svelte";
  import TorrentsView from "./components/TorrentsView.svelte";
  import SearchView from "./components/SearchView.svelte";
  import StatsView from "./components/StatsView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import StatusBar from "./components/StatusBar.svelte";
  import AddDialog from "./components/AddDialog.svelte";
  import Toasts from "./components/Toasts.svelte";
  import ConnectScreen from "./components/ConnectScreen.svelte";

  let dragging = $state(false);

  function openArgs(args: string[]) {
    const magnets = args.filter((a) => a.startsWith("magnet:"));
    const files = args.filter((a) => a.toLowerCase().endsWith(".torrent"));
    if (magnets.length || files.length) store.addFromOutside(magnets, files);
  }

  /** Uma vez: se links magnet/.torrent abrem em outro programa, oferece trocar */
  async function offerDefault() {
    try {
      if (localStorage.getItem("correnteza.assocAsked")) return;
      const { sys } = await import("./lib/api");
      const st = await sys.assocStatus();
      if (!st.supported || (st.magnet === "correnteza" && st.torrent === "correnteza")) return;
      localStorage.setItem("correnteza.assocAsked", "1");
      setTimeout(() => {
        store.toast("Quer que links magnet e arquivos .torrent abram no Correnteza?", "info", 15000, {
          label: "Sim",
          run: () => {
            store.view = "ajustes";
            setTimeout(() => document.getElementById("abrir-torrents")?.scrollIntoView({ behavior: "smooth" }), 100);
          },
        });
      }, 2500);
    } catch {
      /* sem problema */
    }
  }

  onMount(() => {
    store.start();
    const unsub: (() => void)[] = [];

    if (isTauri) {
      (async () => {
        const { listen } = await import("@tauri-apps/api/event");
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const { sys } = await import("./lib/api");
        openArgs(await sys.takePendingArgs());
        offerDefault();
        unsub.push(await listen<string[]>("open-args", (e) => openArgs(e.payload)));
        unsub.push(
          await listen<string>("tray-action", (e) => {
            if (e.payload === "pause_all") store.run("Pausar", () => qbt.stopAll());
            if (e.payload === "resume_all") store.run("Retomar", () => qbt.startAll());
            if (e.payload === "alt_speed") store.run("Limite", () => qbt.toggleAltSpeed());
          })
        );
        unsub.push(
          await getCurrentWebview().onDragDropEvent((e) => {
            const p = e.payload;
            if (p.type === "over" || p.type === "enter") dragging = true;
            else if (p.type === "leave") dragging = false;
            else if (p.type === "drop") {
              dragging = false;
              const files = p.paths.filter((x) => x.toLowerCase().endsWith(".torrent"));
              if (files.length) store.addOpen = { files };
              else store.toast("Solte arquivos .torrent aqui", "info");
            }
          })
        );
      })();
    }

    const onPaste = (e: ClipboardEvent) => {
      const el = e.target as HTMLElement;
      if (el.closest("input, textarea")) return;
      const text = e.clipboardData?.getData("text") ?? "";
      if (/^(magnet:|https?:\/\/.*\.torrent)/im.test(text.trim())) {
        store.addOpen = { urls: text.trim() };
        e.preventDefault();
      }
    };
    window.addEventListener("paste", onPaste);
    const noMenu = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest("input, textarea, .selectable")) e.preventDefault();
    };
    window.addEventListener("contextmenu", noMenu);
    return () => {
      window.removeEventListener("paste", onPaste);
      window.removeEventListener("contextmenu", noMenu);
      unsub.forEach((u) => u());
    };
  });
</script>

{#if store.conn === "ok"}
  <div class="shell">
    <Sidebar />
    <main>
      {#if store.view === "torrents"}
        <TorrentsView />
      {:else if store.view === "busca"}
        <SearchView />
      {:else if store.view === "stats"}
        <StatsView />
      {:else}
        <SettingsView />
      {/if}
    </main>
    <StatusBar />
  </div>
{:else}
  <ConnectScreen />
{/if}

{#if store.addOpen}
  <AddDialog />
{/if}

{#if dragging}
  <div class="drop">
    <div>Solte para adicionar</div>
  </div>
{/if}

<Toasts />

<style>
  .shell {
    display: grid;
    grid-template-columns: 228px 1fr;
    grid-template-rows: 1fr 28px;
    height: 100%;
  }
  main {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .drop {
    position: fixed;
    inset: 10px;
    border: 2px dashed var(--accent);
    border-radius: 10px;
    background: rgba(18, 19, 21, 0.86);
    display: grid;
    place-items: center;
    z-index: 50;
    pointer-events: none;
  }
  .drop div {
    font-size: 18px;
    font-weight: 500;
    color: var(--accent);
  }
</style>
