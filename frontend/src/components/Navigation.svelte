<script lang="ts">
  import { tick } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Columns3 from '@lucide/svelte/icons/columns-3';
  import Plus from '@lucide/svelte/icons/plus';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import Settings from '@lucide/svelte/icons/settings';
  import { deckStore } from '../stores/deck.svelte';
  import { refreshStore } from '../stores/refresh.svelte';

  // 親コンポーネントから受け取るプロパティ
  let { onlist, busy = false }: {
    onlist: () => void;
    busy?: boolean;
  } = $props();

  const maxDecks = 6;
  const deckCount = $derived(deckStore.decks.length);
  const deckLimitReached = $derived(deckCount >= maxDecks);
  const addTitle = $derived(deckLimitReached ? `デックは最大${maxDecks}件まで登録できます。` : 'デック追加');

  // フィード更新ボタンの表示ラベル
  const refreshing = $derived(refreshStore.status?.refreshing ?? false);
  const refreshLabel = $derived(refreshing ? 'フィードを更新中' : 'フィードを更新');

  // テーマ設定
  const themes = [
    { value: 'light', label: 'ライト' },
    { value: 'dark', label: 'ダーク' },
  ] as const;
  type Theme = (typeof themes)[number]['value'];
  const themeKey = 'rss-deck.theme';
  let theme = $state(readTheme());
  let showThemes = $state(false);
  let themeButton: HTMLButtonElement;
  let submenu: HTMLElement;

  // 保存されたテーマの読み込み
  function readTheme(): Theme {
    try {
      // 前回選択したテーマをlocalStorageから取得する。取得できなければライトテーマを返す。
      return localStorage.getItem(themeKey) === 'dark' ? 'dark' : 'light';
    } catch {
      return 'light';
    }
  }

  // テーマの変更をDOMへ反映
  $effect.pre(() => { document.documentElement.dataset.theme = theme; });

  // テーマの変更・保存
  function selectTheme(value: Theme) {
    theme = value;
    try {
      // localStorageにテーマの選択を保存する。
      localStorage.setItem(themeKey, value);
    } catch (error) {
      console.error('Could not save theme preference:', error);
    }
  }

  // キーボードによるテーマメニューの展開
  async function openThemesWithKeyboard(event: KeyboardEvent) {
    if (event.key !== 'ArrowRight') return;
    event.preventDefault();
    showThemes = true;
    await tick();
    submenu?.querySelector<HTMLButtonElement>('[aria-pressed="true"]')?.focus();
  }

  // キーボードによるテーマメニューの格納
  function closeThemesWithKeyboard(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'Escape') return;
    event.preventDefault();
    showThemes = false;
    themeButton.focus();
  }
</script>

<!-- ナビゲーションメニュー -->
<nav aria-label="メインナビゲーション">
  <!-- ナビゲーションメニュー上部 -->
  <!-- デック一覧ボタン -->
  <button type="button" class="item selected" aria-label="デック一覧" aria-current="page" title="デック一覧" onclick={onlist}>
    <Columns3 size="var(--icon-size)" strokeWidth={2} aria-hidden="true" />
  </button>
  <!-- デック追加ボタン -->
  <button type="button" class="item" aria-label="デック追加" title={addTitle}
    onclick={deckStore.requestAddition} disabled={busy || deckLimitReached}>
    <Plus size="var(--icon-size)" strokeWidth={2} aria-hidden="true" />
  </button>
  <!-- フィード更新ボタン -->
  <button type="button" class="item" aria-label={refreshLabel} title={refreshLabel}
    aria-busy={refreshing} onclick={refreshStore.refresh} disabled={busy || refreshing || deckCount === 0}>
    <RotateCw size="var(--icon-size)" strokeWidth={2} aria-hidden="true" />
  </button>
  <!-- ナビゲーションメニュー下部 -->
  <!-- 設定ボタン -->
  <button type="button" class="item settings" aria-label="設定" title="設定" popovertarget="app-settings">
    <Settings size="var(--icon-size)" strokeWidth={2} aria-hidden="true" />
  </button>
  <!-- 設定メニュー -->
  <div id="app-settings" class="settings-menu" popover="auto" role="group" aria-label="設定"
    ontoggle={(event) => { if (event.newState === 'closed') showThemes = false; }}>
    <div class="theme-row">
      <button type="button" bind:this={themeButton} aria-expanded={showThemes} aria-controls="theme-options"
        onclick={() => { showThemes = !showThemes; }} onkeydown={openThemesWithKeyboard}>
        テーマ
        <ChevronRight size={14} aria-hidden="true" />
      </button>
      <div id="theme-options" class="theme-menu" role="group" aria-label="テーマ" hidden={!showThemes} bind:this={submenu}>
        {#each themes as option (option.value)}
          <button type="button" aria-pressed={theme === option.value}
            onclick={() => selectTheme(option.value)} onkeydown={closeThemesWithKeyboard}>
            <span class="theme-check" aria-hidden="true">
              {#if theme === option.value}<Check size={15} />{/if}
            </span>
            {option.label}
          </button>
        {/each}
      </div>
    </div>
  </div>
</nav>

<style>
  /* ナビゲーションメニュー */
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
  /* ナビゲーションメニューのボタン */
  .item {
    display: grid;
    place-items: center;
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
  .item:hover:enabled { background: var(--color-control-hover); }
  .item:active:enabled { background: var(--color-control-pressed); }
  .item:focus-visible { outline: 2px solid var(--color-focus); outline-offset: -2px; }
  .item:disabled { color: var(--color-muted); cursor: not-allowed; }
  .selected { background: var(--color-selected); color: var(--color-selected-text); }
  /* 設定ボタン */
  .settings { margin-top: auto; }
  .settings:has(+ :popover-open) { background: var(--color-selected); }
  /* 設定メニュー */
  .settings-menu, .theme-menu {
    min-width: 104px;
    padding: var(--space-1);
    border: 1px solid var(--color-control-pressed);
    border-radius: var(--radius-control);
    background: var(--color-panel-surface);
    color: var(--color-text);
    box-shadow: 0 4px 12px var(--color-overlay);
    font-size: 13px;
  }
  .settings-menu {
    inset: auto;
    position-area: inline-end span-block-start;
    align-self: end;
    justify-self: start;
    margin: 0 0 0 var(--space-1);
    overflow: visible;
  }
  .theme-row { position: relative; }
  .theme-menu { position: absolute; inset-inline-start: calc(100% + var(--space-1) + 1px); inset-block-end: calc(-1 * var(--space-1) - 1px); }
  .theme-row button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    width: 100%;
    min-height: var(--menu-item-height);
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--space-1);
    background: transparent;
    color: inherit;
    text-align: start;
    white-space: nowrap;
  }
  .theme-menu button { justify-content: flex-start; }
  .theme-check { display: grid; place-items: center; flex: 0 0 15px; }
  .theme-row button[aria-expanded='true'] { background: var(--color-selected); }
  .theme-row button:hover { background: var(--color-control-hover); }
  .theme-row button:focus-visible { outline: 1px solid var(--color-focus); outline-offset: -1px; }
</style>
