<script lang="ts">
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import Plus from '@lucide/svelte/icons/plus';
  import Settings from '@lucide/svelte/icons/settings';

  let { onadd, onlist, busy = false }: { onadd: () => void; onlist: () => void; busy?: boolean } = $props();
</script>

<nav aria-label="メインナビゲーション">
  <button class="item selected" aria-label="デック一覧" aria-current="page" title="デック一覧" onclick={onlist}>
    <span class="icon"><Columns2 size="var(--icon-size)" strokeWidth={1.5} aria-hidden="true" /></span>
  </button>
  <button class="item" aria-label="デック追加" title="デック追加" onclick={onadd} disabled={busy}>
    <span class="icon"><Plus size="var(--icon-size)" strokeWidth={1.5} aria-hidden="true" /></span>
  </button>
  <button class="item settings" aria-label="設定（未実装）" title="設定（未実装）">
    <span class="icon"><Settings size="var(--icon-size)" strokeWidth={1.5} aria-hidden="true" /></span>
  </button>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: var(--nav-rail-width);
    min-height: 0;
    padding-block: var(--space-1);
    overflow: hidden;
    background: var(--color-nav-surface);
  }
  .item {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    height: var(--nav-item-height);
    margin-inline: var(--space-1);
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    transition: background-color var(--motion-fast) var(--motion-easing);
  }
  .settings { margin-top: auto; }
  .selected { background: var(--color-selected); color: var(--color-selected-text); }
  .item:hover:enabled { background: var(--color-control-hover); }
  .item:active:enabled { background: var(--color-control-pressed); }
  .item:focus-visible { outline: 2px solid var(--color-focus); outline-offset: -2px; }
  .item:disabled { color: var(--color-muted); cursor: not-allowed; }
  .icon { display: grid; place-items: center; flex: 0 0 calc(var(--nav-rail-width) - 2 * var(--space-1)); }
</style>
