<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import TitleBar from './components/TitleBar.svelte';
  import Navigation from './components/Navigation.svelte';
  import DeckWorkspace from './components/DeckWorkspace.svelte';
  import StatusBar from './components/StatusBar.svelte';
  import type { RefreshStatus } from './types/refresh';

  let refreshStatus = $state<RefreshStatus | null>(null);
  let deckWorkspace = $state<ReturnType<typeof DeckWorkspace>>();
  const refreshing = $derived(refreshStatus?.refreshing ?? false);

  onMount(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;
    async function subscribe() {
      let receivedUpdate = false;
      try {
        const unsubscribe = await listen<RefreshStatus>('feed-refresh-status', ({ payload }) => {
          if (!disposed) {
            receivedUpdate = true;
            refreshStatus = payload;
          }
        });
        if (disposed) {
          unsubscribe();
          return;
        }
        unlisten = unsubscribe;
      } catch (reason) {
        console.error('更新状態の通知を登録できませんでした。', reason);
      }
      if (disposed || receivedUpdate) return;
      try {
        const snapshot = await invoke<RefreshStatus>('get_refresh_status');
        if (!disposed && !receivedUpdate) refreshStatus = snapshot;
      } catch (reason) {
        console.error('更新状態を取得できませんでした。', reason);
      }
    }
    void subscribe();
    return () => { disposed = true; unlisten?.(); };
  });
</script>

<!-- デフォルトのコンテキストメニューを無効化 -->
<svelte:window oncontextmenu={(event) => event.preventDefault()} />
<!-- アプリケーション全体 -->
<div class="app-shell">
  <!-- タイトルバー -->
  <TitleBar />
  <!-- メインワークスペース -->
  <div class="workspace">
    <Navigation onlist={() => deckWorkspace?.focusList()} onrefresh={() => deckWorkspace?.refreshArticles()}
      busy={!deckWorkspace?.canUseDeckActions()} {refreshing} />
    <DeckWorkspace bind:this={deckWorkspace} {refreshing} />
  </div>
  <!-- ステータスバー -->
  <StatusBar status={refreshStatus} />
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
