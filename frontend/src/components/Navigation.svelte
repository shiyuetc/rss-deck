<script lang="ts">
  let { onadd, onlist, busy = false }: { onadd: () => void; onlist: () => void; busy?: boolean } = $props();
</script>

<nav aria-label="メインナビゲーション">
  <button class="item selected" aria-label="デック一覧" aria-current="page" title="デック一覧" onclick={onlist}>
    <span class="icon"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="7" height="16" rx="1" /><rect x="14" y="4" width="7" height="16" rx="1" /></svg></span>
  </button>
  <button class="item" aria-label="デック追加" title="デック追加" onclick={onadd} disabled={busy}>
    <span class="icon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg></span>
  </button>
  <button class="item settings" aria-label="設定（未実装）" title="設定（未実装）">
    <span class="icon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m9 3-1 3-3 1-2 5 2 5 3 1 1 3h6l1-3 3-1 2-5-2-5-3-1-1-3z" /><circle cx="12" cy="12" r="3" /></svg></span>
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
  svg { width: var(--icon-size); height: var(--icon-size); fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
</style>
