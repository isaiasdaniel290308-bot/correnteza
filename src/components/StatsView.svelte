<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { bytes, speed, ratio } from "../lib/format";
  import { categoryColor } from "../lib/organize";
  import SpeedChart from "./SpeedChart.svelte";

  const s = $derived(store.server);

  const peak = $derived.by(() => {
    void store.historyTick;
    let dl = 0,
      up = 0,
      sumDl = 0;
    for (const x of store.history) {
      dl = Math.max(dl, x.dl);
      up = Math.max(up, x.up);
      sumDl += x.dl;
    }
    return { dl, up, avg: store.history.length ? sumDl / store.history.length : 0 };
  });

  const byCategory = $derived.by(() => {
    const m = new Map<string, { size: number; done: number; count: number; up: number }>();
    for (const t of Object.values(store.torrents)) {
      const k = t.category || "";
      const e = m.get(k) ?? { size: 0, done: 0, count: 0, up: 0 };
      e.size += t.size;
      e.done += t.size - t.amount_left;
      e.count++;
      e.up += t.uploaded;
      m.set(k, e);
    }
    const arr = [...m.entries()].map(([name, v]) => ({ name, ...v })).sort((a, b) => b.size - a.size);
    const max = Math.max(1, ...arr.map((a) => a.size));
    return { arr, max, total: arr.reduce((a, b) => a + b.size, 0) };
  });

  const topSeeds = $derived(
    Object.values(store.torrents)
      .filter((t) => t.uploaded > 0)
      .sort((a, b) => b.uploaded - a.uploaded)
      .slice(0, 6)
  );
</script>

<div class="view scroll">
  <header>
    <h1>Estatísticas</h1>
  </header>

  <section class="chart-sec">
    <div class="now">
      <div>
        <div class="lbl">Baixando</div>
        <div class="big num dl">{speed(s.dl_info_speed)}</div>
        <div class="tiny num">pico {speed(peak.dl)} · média {speed(peak.avg)}</div>
      </div>
      <div>
        <div class="lbl">Enviando</div>
        <div class="big num ul">{speed(s.up_info_speed)}</div>
        <div class="tiny num">pico {speed(peak.up)}</div>
      </div>
      <div class="grow"></div>
      <div class="legend">
        <span><i style:background="var(--accent)"></i>download</span>
        <span><i style:background="var(--up)"></i>upload</span>
        <span class="dim">últimos 10 minutos</span>
      </div>
    </div>
    <SpeedChart samples={store.history} tick={store.historyTick} height={220} />
  </section>

  <section class="strip">
    <div class="cell">
      <div class="lbl">Nesta sessão</div>
      <div class="val num"><span class="dl">↓</span> {bytes(s.dl_info_data)}</div>
      <div class="val num"><span class="ul">↑</span> {bytes(s.up_info_data)}</div>
    </div>
    <div class="cell">
      <div class="lbl">Desde sempre</div>
      <div class="val num"><span class="dl">↓</span> {bytes(s.alltime_dl)}</div>
      <div class="val num"><span class="ul">↑</span> {bytes(s.alltime_ul)}</div>
    </div>
    <div class="cell">
      <div class="lbl">Ratio geral</div>
      <div class="huge num">{s.global_ratio ? s.global_ratio.replace(".", ",") : "—"}</div>
    </div>
    <div class="cell">
      <div class="lbl">Espaço livre</div>
      <div class="huge num">{bytes(s.free_space_on_disk)}</div>
    </div>
    <div class="cell">
      <div class="lbl">Conexões</div>
      <div class="val num">{s.total_peer_connections ?? 0} pares</div>
      <div class="val num dimv">{s.dht_nodes ?? 0} {s.dht_nodes === 1 ? "nó" : "nós"} DHT</div>
    </div>
  </section>

  <div class="two">
    <section class="block">
      <h2>Espaço por categoria <span class="num dim">{bytes(byCategory.total)}</span></h2>
      {#each byCategory.arr as c}
        <div class="catrow">
          <div class="cl">
            <span class="dot" style:background={categoryColor(c.name)}></span>
            <span class="ellipsis">{c.name || "Sem categoria"}</span>
            <span class="dim num">{c.count}</span>
          </div>
          <div class="track">
            <i class="full" style:width="{(c.size / byCategory.max) * 100}%" style:background={categoryColor(c.name)}></i>
            <i class="done" style:width="{(c.done / byCategory.max) * 100}%" style:background={categoryColor(c.name)}></i>
          </div>
          <div class="num cs">{bytes(c.size)}</div>
        </div>
      {:else}
        <div class="dim">Nada ainda.</div>
      {/each}
      <div class="note dim">A parte clara de cada barra é o que já está no disco.</div>
    </section>

    <section class="block">
      <h2>Quem mais você compartilhou</h2>
      {#each topSeeds as t}
        <div class="seed">
          <span class="ellipsis">{t.name}</span>
          <span class="num ul">{bytes(t.uploaded)}</span>
          <span class="num dim r">ratio {ratio(t.ratio)}</span>
        </div>
      {:else}
        <div class="dim">Nenhum envio ainda.</div>
      {/each}
    </section>
  </div>
</div>

<style>
  .view {
    flex: 1;
    min-height: 0;
    padding-bottom: 30px;
  }
  header {
    padding: 14px 22px 4px;
  }
  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  .chart-sec {
    margin: 12px 22px 0;
    padding: 16px 16px 10px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
  }
  .now {
    display: flex;
    align-items: flex-end;
    gap: 40px;
    margin-bottom: 10px;
  }
  .lbl {
    font-size: 12px;
    color: var(--faint);
  }
  .big {
    font-size: 26px;
    font-weight: 500;
    letter-spacing: -0.02em;
    line-height: 1.25;
  }
  .tiny {
    font-size: 11px;
    color: var(--faint);
  }
  .grow {
    flex: 1;
  }
  .legend {
    display: flex;
    gap: 14px;
    font-size: 12px;
    color: var(--dim);
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .legend i {
    width: 10px;
    height: 3px;
    border-radius: 2px;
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
  .strip {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    margin: 14px 22px 0;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }
  .cell {
    padding: 14px 16px;
    border-left: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .cell:first-child {
    border-left: 0;
    padding-left: 2px;
  }
  .val {
    font-size: 13px;
  }
  .dimv {
    color: var(--dim);
  }
  .huge {
    font-size: 20px;
    font-weight: 500;
    margin-top: 2px;
  }
  .two {
    display: grid;
    grid-template-columns: 1.25fr 1fr;
    gap: 28px;
    margin: 22px 22px 0;
  }
  h2 {
    font-size: 13px;
    font-weight: 600;
    margin: 0 0 12px;
    display: flex;
    gap: 8px;
    align-items: baseline;
  }
  h2 .num {
    font-weight: 400;
  }
  .catrow {
    display: grid;
    grid-template-columns: 150px 1fr 80px;
    gap: 12px;
    align-items: center;
    height: 30px;
  }
  .cl {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .cl .num {
    font-size: 11px;
  }
  .track {
    position: relative;
    height: 8px;
    background: var(--line);
    border-radius: 4px;
    overflow: hidden;
  }
  .track i {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border-radius: 4px;
  }
  .track .full {
    opacity: 0.3;
  }
  .cs {
    text-align: right;
    color: var(--dim);
  }
  .note {
    font-size: 11.5px;
    margin-top: 10px;
  }
  .seed {
    display: grid;
    grid-template-columns: 1fr auto 84px;
    gap: 12px;
    height: 30px;
    align-items: center;
    border-bottom: 1px solid var(--line);
  }
  .r {
    text-align: right;
    font-size: 11px;
  }
</style>
