<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { qbt } from "../lib/api";
  import { speed, bytes } from "../lib/format";
  import Icon from "./Icon.svelte";

  const s = $derived(store.server);
  const connLabel: Record<string, string> = { connected: "Conectado", firewalled: "Atrás de firewall", disconnected: "Sem conexão" };
</script>

<footer>
  <span class="conn" class:warn={s.connection_status === "firewalled"} class:bad={s.connection_status === "disconnected"}>
    <span class="dot"></span>
    {connLabel[s.connection_status ?? ""] ?? "—"}
  </span>
  <span class="item num">DHT {s.dht_nodes ?? 0}</span>
  <span class="item num"><Icon name="disk" size={13} /> {bytes(s.free_space_on_disk)} livres</span>
  <span class="grow"></span>
  <button
    class="alt"
    class:on={s.use_alt_speed_limits}
    title="Limite alternativo de velocidade"
    onclick={() => store.run("Limite", () => qbt.toggleAltSpeed())}
  >
    <Icon name="gauge" size={14} />
    Limites alternativos
  </button>
  <span class="item num dl">↓ {speed(s.dl_info_speed)}{#if s.dl_rate_limit}<span class="lim"> / {speed(s.dl_rate_limit)}</span>{/if}</span>
  <span class="item num ul">↑ {speed(s.up_info_speed)}{#if s.up_rate_limit}<span class="lim"> / {speed(s.up_rate_limit)}</span>{/if}</span>
  <span class="item ver">qBittorrent {store.version.app}</span>
</footer>

<style>
  footer {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 14px;
    background: var(--panel);
    border-top: 1px solid var(--line);
    font-size: 11.5px;
    color: var(--faint);
  }
  .grow {
    flex: 1;
  }
  .item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
  }
  .conn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .conn .dot {
    background: var(--ok);
  }
  .conn.warn .dot {
    background: var(--accent);
  }
  .conn.bad .dot {
    background: var(--err);
  }
  .dl {
    color: var(--accent);
  }
  .ul {
    color: var(--up);
  }
  .lim {
    color: var(--faint);
  }
  .alt {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 20px;
    padding: 0 7px;
    border-radius: 4px;
    color: var(--faint);
    font-size: 11.5px;
  }
  .alt:hover {
    color: var(--dim);
    background: var(--hover);
  }
  .alt.on {
    color: var(--accent);
    background: var(--accent-soft);
  }
  .ver {
    color: #4d4c48;
  }
</style>
