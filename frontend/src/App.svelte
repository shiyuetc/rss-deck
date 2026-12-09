<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from './components/TitleBar.svelte';
  import Navigation from './components/Navigation.svelte';
  import DeckWorkspace from './components/DeckWorkspace.svelte';
  import StatusBar from './components/StatusBar.svelte';
  import { refreshStore } from './stores/refresh.svelte';

  let deckWorkspace = $state<ReturnType<typeof DeckWorkspace>>();

  onMount(refreshStore.start);
</script>

<!-- デフォルトのコンテキストメニューを無効化 -->
<svelte:window oncontextmenu={(event) => event.preventDefault()} />
<!-- アプリケーション全体 -->
<div class="app-shell">
  <!-- タイトルバー -->
  <TitleBar />
  <!-- メインワークスペース -->
  <div class="workspace">
    <Navigation onlist={() => deckWorkspace?.focusList()} busy={!deckWorkspace?.canUseDeckActions()} />
    <DeckWorkspace bind:this={deckWorkspace} />
  </div>
  <!-- ステータスバー -->
  <StatusBar />
</div>

<style>
  .app-shell {
    height: 100%;
    display: grid;
    grid-template-rows: var(--titlebar-height) minmax(0, 1fr) 24px;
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
