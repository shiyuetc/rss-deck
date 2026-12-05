<script lang="ts">
  import type { Snippet } from 'svelte';

  let { children }: { children?: Snippet } = $props();
</script>

<main id="main-content" aria-label="デック一覧" tabindex="-1">
  {@render children?.()}
</main>

<style>
  main {
    display: flex;
    align-items: stretch;
    gap: var(--space-3);
    min-width: 0;
    min-height: 0;
    overflow-x: auto;
    overflow-y: hidden;
    background: var(--color-surface);
  }
  main :global(> *) { flex-shrink: 0; }
  main:focus-visible { outline: 2px solid var(--color-focus); outline-offset: -2px; }
</style>
