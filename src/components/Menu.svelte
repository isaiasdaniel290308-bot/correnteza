<script lang="ts" module>
  export interface MenuItem {
    label?: string;
    icon?: string;
    hint?: string;
    danger?: boolean;
    checked?: boolean;
    disabled?: boolean;
    sep?: boolean;
    color?: string;
    submenu?: MenuItem[];
    run?: () => void;
  }
</script>

<script lang="ts">
  import Icon from "./Icon.svelte";
  import Self from "./Menu.svelte";

  let { x, y, items, onclose, nested = false }: { x: number; y: number; items: MenuItem[]; onclose: () => void; nested?: boolean } =
    $props();

  let el: HTMLDivElement | undefined = $state();
  let pos = $state({ left: 0, top: 0 });
  let open = $state<number | null>(null);
  let subPos = $state({ x: 0, y: 0 });

  $effect(() => {
    if (!el) return;
    const r = el.getBoundingClientRect();
    let left = x;
    let top = y;
    if (left + r.width > window.innerWidth - 8) left = nested ? x - r.width - 200 : window.innerWidth - r.width - 8;
    if (top + r.height > window.innerHeight - 8) top = Math.max(8, window.innerHeight - r.height - 8);
    pos = { left, top };
  });

  $effect(() => {
    if (nested) return;
    const down = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest(".menu")) onclose();
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && onclose();
    setTimeout(() => window.addEventListener("mousedown", down), 0);
    window.addEventListener("keydown", key);
    window.addEventListener("blur", onclose);
    return () => {
      window.removeEventListener("mousedown", down);
      window.removeEventListener("keydown", key);
      window.removeEventListener("blur", onclose);
    };
  });

  function enter(i: number, e: MouseEvent) {
    const it = items[i];
    if (it.submenu) {
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      subPos = { x: r.right + 2, y: r.top - 5 };
      open = i;
    } else open = null;
  }
</script>

<div class="menu" bind:this={el} style:left="{pos.left}px" style:top="{pos.top}px" role="menu">
  {#each items as it, i}
    {#if it.sep}
      <div class="sep"></div>
    {:else}
      <button
        class="mi"
        class:danger={it.danger}
        class:open={open === i}
        disabled={it.disabled}
        onmouseenter={(e) => enter(i, e)}
        onclick={() => {
          if (it.submenu) return;
          it.run?.();
          onclose();
        }}
      >
        <span class="ic">
          {#if it.checked}
            <Icon name="check" size={14} />
          {:else if it.color}
            <span class="dot" style:background={it.color}></span>
          {:else if it.icon}
            <Icon name={it.icon} size={15} />
          {/if}
        </span>
        <span class="txt">{it.label}</span>
        {#if it.submenu}
          <Icon name="chevronRight" size={13} />
        {:else if it.hint}
          <span class="hint">{it.hint}</span>
        {/if}
      </button>
    {/if}
  {/each}
</div>

{#if open !== null && items[open]?.submenu}
  <Self x={subPos.x} y={subPos.y} items={items[open].submenu!} {onclose} nested />
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 60;
    min-width: 210px;
    max-height: 70vh;
    overflow-y: auto;
    padding: 5px;
    background: #1f2125;
    border: 1px solid var(--line-2);
    border-radius: 8px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
  }
  .mi {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 30px;
    padding: 0 9px;
    border-radius: 5px;
    text-align: left;
    color: var(--text);
  }
  .mi:hover:not(:disabled),
  .mi.open {
    background: #2a2d33;
  }
  .mi:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .mi.danger {
    color: var(--err);
  }
  .ic {
    width: 16px;
    display: grid;
    place-items: center;
    color: var(--dim);
  }
  .danger .ic {
    color: var(--err);
  }
  .txt {
    flex: 1;
    white-space: nowrap;
  }
  .hint {
    font-size: 11px;
    color: var(--faint);
    font-family: var(--mono);
  }
  .sep {
    height: 1px;
    background: var(--line-2);
    margin: 4px 6px;
  }
</style>
