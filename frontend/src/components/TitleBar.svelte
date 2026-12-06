<script lang="ts">
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import appIcon from '../assets/app.svg';

  let { title = 'RSS Deck' }: { title?: string } = $props();
  const appWindow = isTauri() ? getCurrentWindow() : null;
  let maximized = $state(false);
  let busy = $state(false);
  let error = $state('');
  let disposed = false;
  let stateRequest = 0;

  function reportError(cause: unknown) {
    if (disposed) return;
    error = 'ウィンドウ操作に失敗しました。もう一度お試しください。';
    console.error('Window control failed:', cause);
  }

  async function syncMaximized() {
    if (!appWindow) return;
    const request = ++stateRequest;
    try {
      const value = await appWindow.isMaximized();
      // An older response must not overwrite a more recent OS state query.
      if (!disposed && request === stateRequest) maximized = value;
    } catch (cause) {
      reportError(cause);
    }
  }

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

  async function operate(action: 'minimize' | 'toggleMaximize' | 'close') {
    if (!appWindow || busy) return;
    busy = true;
    error = '';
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

<header class="titlebar">
  <!-- Only this region participates in native dragging / double-clicking. -->
  <div class="drag-region" data-tauri-drag-region>
    <img class="app-icon" src={appIcon} alt="" width="16" height="16" draggable="false" />
    <span data-tauri-drag-region>{title}</span>
  </div>
  <div class="controls">
    <button aria-label="最小化" title="最小化" disabled={!appWindow || busy} onclick={() => operate('minimize')}>
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6.5h10" /></svg>
    </button>
    <button aria-label={maximized ? '元のサイズに戻す' : '最大化'} title={maximized ? '元のサイズに戻す' : '最大化'} disabled={!appWindow || busy} onclick={() => operate('toggleMaximize')}>
      <svg viewBox="0 0 12 12" aria-hidden="true">
        {#if maximized}
          <path d="M3.5 3.5v-2h7v7h-2M1.5 3.5h7v7h-7z" />
        {:else}
          <path d="M1.5 1.5h9v9h-9z" />
        {/if}
      </svg>
    </button>
    <button class="close" aria-label="閉じる" title="閉じる" disabled={!appWindow || busy} onclick={() => operate('close')}>
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="m1.5 1.5 9 9m0-9-9 9" /></svg>
    </button>
  </div>
</header>
{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .titlebar {
    height: var(--titlebar-height);
    display: flex;
    background: var(--color-surface);
    color: var(--color-text);
    user-select: none;
  }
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
  .app-icon { flex-shrink: 0; pointer-events: none; }
  .drag-region span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .controls { display: flex; flex-shrink: 0; }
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
  .error { position: fixed; top: var(--titlebar-height); left: 12px; right: 12px; margin: 0; padding: 8px; background: var(--color-surface); color: var(--color-danger-text); font-size: 12px; }
  @media (prefers-reduced-motion: reduce) { button { transition: none; } }
</style>
