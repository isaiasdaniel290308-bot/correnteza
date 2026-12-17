<script lang="ts">
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="stack">
  {#each store.toasts as t (t.id)}
    <div class="toast {t.tone}">
      <div class="row">
        <span class="mark"></span>
        <span class="text">{t.text}</span>
        {#if t.action}
          <button class="act" onclick={() => t.action?.run()}>{t.action.label}</button>
        {/if}
        <button class="icon-btn x" onclick={() => store.dismiss(t.id)} aria-label="Fechar"><Icon name="x" size={13} /></button>
      </div>
      {#if t.progress !== undefined}
        <div class="bar"><i style:width="{t.progress * 100}%"></i></div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .stack {
    position: fixed;
    right: 16px;
    bottom: 40px;
    z-index: 70;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 360px;
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    background: #202226;
    border: 1px solid var(--line-2);
    border-radius: 8px;
    padding: 10px 8px 10px 12px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.4);
    animation: in 0.18s ease;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .mark {
    width: 3px;
    align-self: stretch;
    border-radius: 2px;
    background: var(--dim);
  }
  .ok .mark {
    background: var(--ok);
  }
  .erro .mark {
    background: var(--err);
  }
  .info .mark {
    background: var(--accent);
  }
  .text {
    flex: 1;
    min-width: 0;
    word-break: break-word;
  }
  .act {
    color: var(--accent);
    font-weight: 500;
    padding: 0 4px;
  }
  .x {
    width: 22px;
    height: 22px;
  }
  .bar {
    margin: 9px 4px 0 13px;
  }
  @keyframes in {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
