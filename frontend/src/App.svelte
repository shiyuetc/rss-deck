<script lang="ts">
  import TitleBar from './components/TitleBar.svelte';
  import DeckWorkspace from './components/DeckWorkspace.svelte';
</script>

<div class="app-shell">
  <TitleBar />
  <div class="workspace">
    <DeckWorkspace />
  </div>
</div>

<style>
  .app-shell {
    height: 100%;
    display: grid;
    grid-template-rows: var(--titlebar-height) minmax(0, 1fr);
    background: var(--color-surface);
    color: var(--color-text);
  }

  .workspace {
    display: grid;
    grid-template-columns: var(--nav-rail-width) minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
  }
</style>
