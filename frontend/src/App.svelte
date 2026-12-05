<script lang="ts">
  import TitleBar from './components/TitleBar.svelte';
  import Navigation from './components/Navigation.svelte';
  import MainContent from './components/MainContent.svelte';
</script>

<div class="app-shell">
  <TitleBar />
  <div class="workspace">
    <Navigation />
    <MainContent />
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
