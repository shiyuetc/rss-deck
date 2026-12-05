<script lang="ts">
  import TitleBar from './components/TitleBar.svelte';
</script>

<div class="app-shell">
  <TitleBar />
  <main>
    <h1>RSS Deck</h1>
  </main>
</div>

<style>
  .app-shell {
    height: 100%;
    display: grid;
    grid-template-rows: var(--titlebar-height) minmax(0, 1fr);
    background: var(--color-surface);
    color: var(--color-text);
  }

  main {
    display: grid;
    min-width: 0;
    overflow: auto;
    place-items: center;
  }

  h1 {
    font-size: 2rem;
    font-weight: 600;
    letter-spacing: -0.03em;
  }
</style>
