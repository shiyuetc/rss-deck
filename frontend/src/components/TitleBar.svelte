<script lang="ts">
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import appIcon from '../assets/app.svg';

  // 親コンポーネントから受け取るプロパティ
  let { title = 'RSS Deck' }: { title?: string } = $props();
  const appWindow = isTauri() ? getCurrentWindow() : null;
  let maximized = $state(false);
  let busy = $state(false);
  let disposed = false;
  let stateRequest = 0;

  // ウィンドウ操作ボタンの表示ラベル
  const maximizeLabel = $derived(maximized ? '元のサイズに戻す' : '最大化');

  // ウィンドウ操作のエラーのコンソール出力
  function reportError(cause: unknown) {
    if (disposed) return;
    console.error('Window control failed:', cause);
  }

  // ウィンドウの最大化状態の同期
  async function syncMaximized() {
    if (!appWindow) return;
    const request = ++stateRequest;
    try {
      const value = await appWindow.isMaximized();
      // OSの最大化状態を取得し、最新の取得結果のみを反映する
      if (!disposed && request === stateRequest) maximized = value;
    } catch (cause) {
      reportError(cause);
    }
  }

  // ウィンドウイベント登録と解除処理の管理
  onMount(() => {
    const listeners: UnlistenFn[] = [];
    async function register(subscription: Promise<UnlistenFn>) {
      try {
        const unlisten = await subscription;
        if (disposed) unlisten();
        else listeners.push(unlisten);
      } catch (cause) {
        reportError(cause);
      }
    }
    if (appWindow) {
      void register(appWindow.onResized(() => { void syncMaximized(); }));
      void register(appWindow.onFocusChanged(() => { void syncMaximized(); }));
      void syncMaximized();
    }
    return () => {
      disposed = true;
      for (const unlisten of listeners) unlisten();
    };
  });

  // ウィンドウ操作の実行（多重実行防止・エラー処理を含む）
  async function operate(action: 'minimize' | 'toggleMaximize' | 'close') {
    if (!appWindow || busy) return;
    busy = true;
    try {
      await appWindow[action]();
      if (action === 'toggleMaximize') await syncMaximized();
    } catch (cause) {
      reportError(cause);
    } finally {
      if (!disposed) busy = false;
    }
  }
</script>

<!-- タイトルバー -->
<header class="titlebar">
  <!-- ウィンドウ移動領域 -->
  <div class="drag-region" data-tauri-drag-region>
    <!-- アプリアイコン・タイトル -->
    <img class="app-icon" src={appIcon} alt="" width="16" height="16" draggable="false" />
    <span data-tauri-drag-region>{title}</span>
  </div>
  <!-- ウィンドウ操作領域 -->
  <div class="controls">
    <!-- 最小化ボタン -->
    <button type="button" aria-label="最小化" title="最小化" disabled={!appWindow || busy} onclick={() => operate('minimize')}>
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6.5h10" /></svg>
    </button>
    <!-- 最大化・復元ボタン -->
    <button type="button" aria-label={maximizeLabel} title={maximizeLabel} disabled={!appWindow || busy} onclick={() => operate('toggleMaximize')}>
      <svg viewBox="0 0 12 12" aria-hidden="true">
        {#if maximized}
          <path d="M3.5 3.5v-2h7v7h-2M1.5 3.5h7v7h-7z" />
        {:else}
          <path d="M1.5 1.5h9v9h-9z" />
        {/if}
      </svg>
    </button>
    <!-- 閉じるボタン -->
    <button type="button" class="close" aria-label="閉じる" title="閉じる" disabled={!appWindow || busy} onclick={() => operate('close')}>
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="m1.5 1.5 9 9m0-9-9 9" /></svg>
    </button>
  </div>
</header>

<style>
  /* タイトルバー */
  .titlebar {
    height: var(--titlebar-height);
    display: flex;
    background: var(--color-surface);
    color: var(--color-text);
    user-select: none;
  }
  /* ウィンドウ移動領域 */
  .drag-region {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex: 1;
    min-width: 0;
    padding-inline: 14px;
    font-size: 12px;
    font-weight: 600;
  }
  /* アプリアイコン */
  .app-icon { flex-shrink: 0; pointer-events: none; }
  /* タイトルテキスト */
  .drag-region span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  /* ウィンドウ操作領域 */
  .controls { display: flex; flex-shrink: 0; }
  /* ウィンドウ操作ボタン */
  button {
    display: grid;
    place-items: center;
    width: var(--window-control-width);
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: inherit;
    transition: background-color 100ms ease, color 100ms ease;
  }
  button:hover:enabled { background: var(--color-control-hover); }
  button:active:enabled { background: var(--color-control-pressed); }
  button:focus-visible { outline: 2px solid var(--color-focus); outline-offset: -3px; }
  button:disabled { opacity: 0.5; }
  .close:hover:enabled { background: var(--color-close-hover); color: var(--color-on-danger); }
  .close:active:enabled { background: var(--color-close-pressed); color: var(--color-on-danger); }
  svg { width: 12px; height: 12px; fill: none; stroke: currentColor; stroke-width: 1; pointer-events: none; }
  @media (prefers-reduced-motion: reduce) { button { transition: none; } }
</style>
