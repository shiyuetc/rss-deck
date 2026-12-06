<script lang="ts">
  import { onMount, tick } from 'svelte';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Plus from '@lucide/svelte/icons/plus';
  import Rss from '@lucide/svelte/icons/rss';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import Navigation from './Navigation.svelte';

  type Deck = { id: number; name: string };
  type Feed = { id: number; url: string };
  type Article = { deck_id: number; id: number; feed_id: number; feed_title: string; title: string | null; summary: string | null; date: string | null; url: string | null };
  type DeckArticles = { articles: Article[]; feed_icons: Record<number, string> };
  type RefreshResult = { status: 'saved' | 'unregistered' } | { status: 'failed'; message: string };
  const maxDeckNameLength = 20;
  const articleDateTime = new Intl.DateTimeFormat('ja-JP', {
    month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23',
  });
  let decks = $state<Deck[]>([]);
  let articles = $state(new Map<number, Article[]>());
  let feedIcons = $state<Record<number, string>>({});
  let brokenFeedIcons = $state<Record<number, string>>({});
  let refreshing = $state(false);
  let refreshError = $state('');
  let articleError = $state('');
  let busy = $state(true);
  let loaded = $state(false);
  let error = $state('');
  let dialogError = $state('');
  let mode = $state<'create' | 'rename' | 'delete' | 'feeds'>('create');
  let target = $state<Deck | null>(null);
  let name = $state('');
  let feeds = $state<Feed[]>([]);
  let feedsLoaded = $state(false);
  let feedUrl = $state('');
  let feedInput = $state<HTMLInputElement>();
  let deckList: HTMLElement;
  let dialog: HTMLDialogElement;
  let articleDialog: HTMLDialogElement;
  let selectedArticle = $state<Article | null>(null);
  let articleLinkError = $state('');
  let articleListLinkError = $state('');
  let input = $state<HTMLInputElement>();
  let opener: HTMLElement | null = null;
  let mounted = true;
  let articleRequest = 0;
  let draggedIndex = $state<number | null>(null);
  let dropSlot = $state<number | null>(null);
  let pendingDrag: { pointerId: number; index: number; x: number; y: number } | null = null;
  let dragX = 0;
  let scrollFrame = 0;
  let reorderNotice = $state('');
  let canReorder = $derived(loaded && !busy && decks.length > 1);

  const message = (reason: unknown) => typeof reason === 'string' ? reason : '操作に失敗しました。もう一度お試しください。';
  const isArticleUrl = (url: string | null) => url !== null && /^https?:\/\//i.test(url);

  async function load() {
    busy = true;
    error = '';
    try {
      const result = await invoke<Deck[]>('list_decks');
      if (mounted) {
        decks = result;
        loaded = true;
        await loadArticles();
      }
    } catch (reason) {
      if (mounted) { error = message(reason); loaded = false; }
    } finally { if (mounted) busy = false; }
  }

  onMount(() => {
    let unlisten: UnlistenFn | undefined;
    async function initialize() {
      try {
        const unsubscribe = await listen<RefreshResult[]>('feeds-refreshed', ({ payload }) => {
          if (mounted) void applyRefreshResults(payload);
        });
        if (!mounted) {
          unsubscribe();
          return;
        }
        unlisten = unsubscribe;
      } catch (reason) {
        console.error('自動更新の通知を登録できませんでした。', reason);
      }
      if (mounted) await load();
    }
    void initialize();
    return () => { mounted = false; unlisten?.(); stopDrag(); };
  });

  function summaryText(html: string | null) {
    if (!html) return null;
    const template = document.createElement('template');
    template.innerHTML = html;
    return template.content.textContent?.replace(/\s+/g, ' ').trim() || null;
  }

  async function openArticle(article: Article) {
    selectedArticle = article;
    articleLinkError = '';
    await tick();
    if (mounted && !articleDialog.open) articleDialog.showModal();
  }

  async function openOriginalArticle(event: MouseEvent, article: Article, fromList = false) {
    event.preventDefault();
    event.stopPropagation();
    if (fromList) articleListLinkError = '';
    else articleLinkError = '';
    try {
      await invoke('open_article_url', { url: article.url });
    } catch (reason) {
      if (fromList) articleListLinkError = message(reason);
      else if (selectedArticle === article) articleLinkError = message(reason);
    }
  }

  async function loadArticles() {
    const request = ++articleRequest;
    articleError = '';
    try {
      const { articles: rows, feed_icons } = await invoke<DeckArticles>('list_deck_articles');
      const byDeck = new Map<number, Article[]>();
      for (const row of rows) {
        row.summary = summaryText(row.summary);
        const items = byDeck.get(row.deck_id);
        if (items) items.push(row);
        else byDeck.set(row.deck_id, [row]);
      }
      if (mounted && request === articleRequest) {
        articles = byDeck;
        feedIcons = feed_icons;
      }
    } catch (reason) {
      if (mounted && request === articleRequest) articleError = message(reason);
    }
  }

  async function applyRefreshResults(results: RefreshResult[]) {
    const failures = results.filter(result => result.status === 'failed');
    const errors = [...new Set(failures.map(result => result.message))];
    refreshError = failures.length > 0
      ? `${failures.length}件のフィードを更新できませんでした。${errors.join(' ')}`
      : '';
    await loadArticles();
  }

  async function refreshArticles() {
    if (busy || !loaded || decks.length === 0) return;
    busy = true;
    refreshing = true;
    refreshError = '';
    try {
      const results = await invoke<RefreshResult[]>('refresh_feeds');
      await applyRefreshResults(results);
    } catch (reason) {
      refreshError = message(reason);
    } finally {
      refreshing = false;
      busy = false;
    }
  }

  function focusList() { deckList?.focus(); }

  async function open(nextMode: typeof mode, deck: Deck | null = null, trigger = document.activeElement) {
    if (busy || !loaded) return;
    opener = trigger instanceof HTMLElement ? trigger : null;
    mode = nextMode;
    target = deck;
    name = deck?.name ?? '';
    dialogError = '';
    dialog.showModal();
    if (nextMode === 'feeds') {
      feeds = [];
      feedsLoaded = false;
      feedUrl = '';
      await loadFeeds();
      await tick();
      feedInput?.focus();
      return;
    }
    await tick();
    if (mode !== 'delete') { input?.focus(); input?.select(); }
  }

  function openDeckAction(event: MouseEvent, action: 'rename' | 'feeds' | 'delete', deck: Deck) {
    const item = event.currentTarget as HTMLButtonElement;
    const trigger = item.closest('header')?.querySelector<HTMLButtonElement>('.deck-menu-trigger');
    item.closest<HTMLElement>('[popover]')?.hidePopover();
    void open(action, deck, trigger);
  }

  function restoreFocus() {
    if (opener?.isConnected && !(opener instanceof HTMLButtonElement && opener.disabled)) opener.focus();
    else focusList();
  }

  async function loadFeeds() {
    if (busy || !target) return;
    busy = true;
    dialogError = '';
    try {
      feeds = await invoke<Feed[]>('list_deck_feeds', { deckId: target.id });
      feedsLoaded = true;
    } catch (reason) {
      dialogError = message(reason);
    } finally {
      busy = false;
    }
  }

  async function addFeed(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !feedsLoaded || !target) return;
    busy = true;
    dialogError = '';
    try {
      const feed = await invoke<Feed>('add_deck_feed', { deckId: target.id, url: feedUrl });
      if (!feeds.some(item => item.id === feed.id)) {
        feeds = [...feeds, feed].sort((a, b) => a.id - b.id);
      }
      feedUrl = '';
      await loadArticles();
    } catch (reason) {
      dialogError = message(reason);
    } finally {
      busy = false;
      await tick();
      feedInput?.focus();
    }
  }

  async function removeFeed(feedId: number) {
    if (busy || !target) return;
    busy = true;
    dialogError = '';
    try {
      await invoke('remove_deck_feed', { deckId: target.id, feedId });
      feeds = feeds.filter(feed => feed.id !== feedId);
      await loadArticles();
    } catch (reason) {
      dialogError = message(reason);
    } finally {
      busy = false;
      await tick();
      feedInput?.focus();
    }
  }

  function limitDeckName(event: Event & { currentTarget: HTMLInputElement }) {
    if (event instanceof InputEvent && event.isComposing) return;
    const field = event.currentTarget;
    const characters = Array.from(field.value);
    if (characters.length <= maxDeckNameLength) return;
    const limited = characters.slice(0, maxDeckNameLength).join('');
    field.value = limited;
    name = limited;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const trimmed = name.trim();
    if (mode !== 'delete' && (!trimmed || Array.from(trimmed).length > maxDeckNameLength)) {
      dialogError = `デック名は1〜${maxDeckNameLength}文字で入力してください。`;
      return;
    }
    busy = true;
    dialogError = '';
    try {
      if (mode === 'create') await invoke('create_deck', { name: trimmed });
      else if (mode === 'rename') await invoke('rename_deck', { id: target!.id, name: trimmed });
      else await invoke('delete_deck', { id: target!.id });
    } catch (reason) {
      dialogError = message(reason);
      busy = false;
      return;
    }
    // A failed refresh must not leave a successful mutation looking retryable.
    await load();
    dialog.close();
  }

  async function moveDeck(index: number, destination: number) {
    if (!canReorder || destination < 0 || destination >= decks.length || index === destination) return;
    const ids = decks.map(deck => deck.id);
    const [id] = ids.splice(index, 1);
    const name = decks[index].name;
    ids.splice(destination, 0, id);
    busy = true;
    error = '';
    reorderNotice = '';
    try {
      await invoke('reorder_decks', { ids });
      await load();
      if (loaded) reorderNotice = `${name}を${destination + 1}番目に移動しました。`;
    } catch (reason) {
      error = message(reason);
      loaded = false;
      busy = false;
    }
  }

  async function reorderWithKeyboard(event: KeyboardEvent, index: number) {
    if (!canReorder || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')) return;
    event.preventDefault();
    const handle = event.currentTarget as HTMLButtonElement;
    await moveDeck(index, index + (event.key === 'ArrowLeft' ? -1 : 1));
    await tick();
    if (handle.isConnected && (document.activeElement === document.body || document.activeElement === handle)) {
      handle.focus({ preventScroll: true });
      handle.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
  }

  function startDrag(event: PointerEvent, index: number) {
    if (!canReorder || pendingDrag || event.button !== 0 || !event.isPrimary) return;
    const handle = event.currentTarget as HTMLButtonElement;
    handle.setPointerCapture(event.pointerId);
    pendingDrag = { pointerId: event.pointerId, index, x: event.clientX, y: event.clientY };
  }

  function slotAt(clientX: number) {
    const cards = Array.from(deckList.querySelectorAll<HTMLElement>(':scope > .deck'));
    const slot = cards.findIndex(card => {
      const { left, width } = card.getBoundingClientRect();
      return clientX < left + width / 2;
    });
    return slot === -1 ? cards.length : slot;
  }

  function stopHover() {
    cancelAnimationFrame(scrollFrame);
    scrollFrame = 0;
    dropSlot = null;
  }

  function stopDrag() {
    stopHover();
    draggedIndex = null;
    pendingDrag = null;
  }

  function scrollEdge() {
    scrollFrame = 0;
    if (draggedIndex === null || dropSlot === null) return;
    const { left, right, width } = deckList.getBoundingClientRect();
    const edge = Math.min(64, width / 3);
    const speed = dragX < left + edge ? -12 : dragX > right - edge ? 12 : 0;
    const previous = deckList.scrollLeft;
    deckList.scrollLeft += speed;
    if (deckList.scrollLeft !== previous) {
      dropSlot = slotAt(dragX);
      scrollFrame = requestAnimationFrame(scrollEdge);
    }
  }

  function dragOver(event: PointerEvent) {
    if (pendingDrag?.pointerId !== event.pointerId || !canReorder) return;
    if (draggedIndex === null) {
      if (Math.hypot(event.clientX - pendingDrag.x, event.clientY - pendingDrag.y) < 5) return;
      draggedIndex = pendingDrag.index;
    }
    if (!insideDeckList(event)) {
      stopHover();
      return;
    }
    dragX = event.clientX;
    dropSlot = slotAt(dragX);
    if (!scrollFrame) scrollFrame = requestAnimationFrame(scrollEdge);
  }

  function insideDeckList(event: PointerEvent) {
    const { left, right, top, bottom } = deckList.getBoundingClientRect();
    return event.clientX >= left && event.clientX < right && event.clientY >= top && event.clientY < bottom;
  }

  function dropDeck(event: PointerEvent) {
    if (pendingDrag?.pointerId !== event.pointerId) return;
    const index = draggedIndex;
    stopDrag();
    if (index === null || !insideDeckList(event)) return;
    const slot = slotAt(event.clientX);
    void moveDeck(index, slot > index ? slot - 1 : slot);
  }

  function cancelDrag(event: PointerEvent) {
    if (pendingDrag?.pointerId === event.pointerId) stopDrag();
  }
</script>

<svelte:window onblur={stopDrag} />
<Navigation onadd={() => void open('create')} onlist={focusList} onrefresh={refreshArticles}
  busy={busy || !loaded} canRefresh={decks.length > 0} {refreshing} />
<section class="content" aria-label="デック管理" aria-busy={busy}>
  {#if refreshError}<div class="notice" role="alert">{refreshError}</div>{/if}
  {#if articleError}<div class="notice" role="alert">{articleError} <button onclick={load} disabled={busy}>再読み込み</button></div>{/if}
  {#if articleListLinkError}<div class="notice" role="alert">{articleListLinkError}</div>{/if}
  {#if error}
    <div class="notice" role="alert">{error} <button onclick={load} disabled={busy}>再読み込み</button></div>
  {/if}
  <span id="deck-reorder-hint" class="visually-hidden">ハンドルをドラッグするか、フォーカスして左右の矢印キーで移動できます。</span>
  <span class="visually-hidden" role="status">{reorderNotice}</span>
  <main bind:this={deckList} aria-label="デック一覧" tabindex="-1">
    {#if !loaded && busy}
      <p class="empty" role="status">読み込み中…</p>
    {:else if loaded && decks.length === 0}
      <div class="empty">
        <p>デックがありません</p>
        <button type="button" class="primary" onclick={() => open('create')} disabled={busy}>
          <Plus size={14} aria-hidden="true" />
          デックを追加
        </button>
      </div>
    {/if}
    {#each decks as deck, index (deck.id)}
      <section class="deck" aria-label={deck.name} class:dragged={draggedIndex === index}
        class:drop-before={dropSlot === index} class:drop-after={index === decks.length - 1 && dropSlot === decks.length}>
        <header>
          <button type="button" class="deck-handle" class:reorderable={canReorder} disabled={decks.length < 2}
            aria-label={`${deck.name}を並び替え`} aria-disabled={!canReorder}
            aria-describedby="deck-reorder-hint" aria-keyshortcuts="ArrowLeft ArrowRight"
            title="デックを並び替え" onpointerdown={(event) => startDrag(event, index)} onpointermove={dragOver}
            onpointerup={dropDeck} onpointercancel={cancelDrag} onlostpointercapture={cancelDrag}
            onkeydown={(event) => reorderWithKeyboard(event, index)}>
            <GripVertical size={16} strokeWidth={1.5} fill="currentColor" aria-hidden="true" />
          </button>
          <h2 title={deck.name}>{deck.name}</h2>
          <button type="button" class="deck-menu-trigger" popovertarget={`deck-actions-${deck.id}`}
            disabled={busy || !loaded} aria-label={`${deck.name}の操作メニュー`} title="デックの操作">
            <Ellipsis size={18} strokeWidth={1.5} aria-hidden="true" />
          </button>
          <div class="deck-menu" id={`deck-actions-${deck.id}`} popover="auto" role="group" aria-label={`${deck.name}の操作`}>
            <button type="button" onclick={(event) => openDeckAction(event, 'feeds', deck)}>フィード管理</button>
            <hr class="deck-menu-separator" />
            <button type="button" onclick={(event) => openDeckAction(event, 'rename', deck)}>名前変更</button>
            <button type="button" class="delete-action" onclick={(event) => openDeckAction(event, 'delete', deck)}>削除</button>
          </div>
        </header>
        {#if articles.get(deck.id)?.length}
          <ul class="article-list" aria-label={`${deck.name}の記事`}>
            {#each articles.get(deck.id) ?? [] as item (item.id)}
              {@const title = item.title || '無題の記事'}
              <li class="article-row">
                <button type="button" class="article-trigger" aria-haspopup="dialog"
                  aria-label={`${title}の詳細を開く`} onclick={() => openArticle(item)}></button>
                {@render articleMeta(item)}
                <h3 class="article-title">
                  {#if isArticleUrl(item.url)}
                    <a href={item.url} onclick={(event) => openOriginalArticle(event, item, true)}>{title}</a>
                  {:else}
                    {title}
                  {/if}
                </h3>
                {#if item.summary}<p class="article-preview">{item.summary}</p>{/if}
              </li>
            {/each}
          </ul>
        {:else if loaded && !articleError}
          <p class="article-empty">表示できる記事がありません</p>
        {/if}
      </section>
    {/each}
  </main>
</section>

{#snippet articleMeta(item: Article)}
  {@const icon = feedIcons[item.feed_id]}
  <span class="article-meta">
    <span class="article-source-icon" aria-hidden="true">
      {#if icon && brokenFeedIcons[item.feed_id] !== icon}
        <img src={icon} alt="" width="14" height="14" onerror={() => { brokenFeedIcons[item.feed_id] = icon; }} />
      {:else}
        <Rss size={14} />
      {/if}
    </span>
    <span class="article-source" title={item.feed_title}>{item.feed_title}</span>
    {#if item.date}
      {@const date = new Date(item.date)}
      {#if Number.isFinite(date.getTime())}
        <time datetime={item.date}>{articleDateTime.format(date)}</time>
      {/if}
    {/if}
  </span>
{/snippet}

<dialog class="article-dialog" bind:this={articleDialog} aria-labelledby="article-dialog-title" closedby="any">
  {#if selectedArticle}
    <header class="article-dialog-header">
      {@render articleMeta(selectedArticle)}
      <form method="dialog">
        <button type="submit" aria-label="閉じる" title="閉じる">
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="m1.5 1.5 9 9m0-9-9 9" /></svg>
        </button>
      </form>
    </header>
    <h2 id="article-dialog-title">{selectedArticle.title || '無題の記事'}</h2>
    <p>{selectedArticle.summary || 'フィードに記事の概要がありません。'}</p>
    {#if isArticleUrl(selectedArticle.url)}
      {@const article = selectedArticle}
      <footer class="article-dialog-footer">
        <a href={article.url} onclick={(event) => openOriginalArticle(event, article)}>
          元記事を開く
          <ExternalLink size={14} aria-hidden="true" />
        </a>
        {#if articleLinkError}<p class="error" role="alert">{articleLinkError}</p>{/if}
      </footer>
    {/if}
  {/if}
</dialog>

<dialog bind:this={dialog} aria-labelledby="deck-dialog-title" onclose={restoreFocus} oncancel={(event) => { if (busy) event.preventDefault(); }}>
  {#if mode === 'feeds'}
    <h2 id="deck-dialog-title">{target?.name}のフィード管理</h2>
    <form onsubmit={addFeed}>
      <label for="feed-url">フィード URL</label>
      <div class="feed-row">
        <input bind:this={feedInput} id="feed-url" bind:value={feedUrl} inputmode="url" required disabled={busy || !feedsLoaded} autocomplete="off" />
        <button type="submit" class="primary" disabled={busy || !feedsLoaded}>登録</button>
      </div>
    </form>
    {#if dialogError}<p class="error feed-status" role="alert">{dialogError}</p>{/if}
    {#if !feedsLoaded && busy}
      <p class="feed-status" role="status">読み込み中…</p>
    {:else if !feedsLoaded}
      <button type="button" onclick={loadFeeds}>再読み込み</button>
    {:else if feeds.length === 0}
      <p class="feed-status">登録済みのフィードはありません</p>
    {:else}
      <ul class="feed-list" aria-label="登録済みフィード">
        {#each feeds as feed (feed.id)}
          <li class="feed-row">
            <span>{feed.url}</span>
            <button type="button" disabled={busy} aria-label={`${feed.url}の登録を解除`} onclick={() => removeFeed(feed.id)}>解除</button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="dialog-actions">
      <button type="button" disabled={busy} onclick={() => dialog.close()}>閉じる</button>
    </div>
  {:else}
    <form onsubmit={submit}>
      <h2 id="deck-dialog-title">{mode === 'create' ? 'デックを追加' : mode === 'rename' ? 'デック名を変更' : 'デックを削除'}</h2>
      {#if mode === 'delete'}
        <p class="confirmation">「{target?.name}」を削除します。この操作は取り消せません。</p>
      {:else}
        <label for="deck-name">デック名</label>
        <input bind:this={input} id="deck-name" bind:value={name} oninput={limitDeckName}
          oncompositionend={limitDeckName} required disabled={busy} autocomplete="off" aria-describedby="name-hint" />
        <small id="name-hint">1〜{maxDeckNameLength}文字</small>
      {/if}
      {#if dialogError}<p class="error" role="alert">{dialogError}</p>{/if}
      <div class="dialog-actions">
        <button type="button" disabled={busy} onclick={() => dialog.close()}>キャンセル</button>
        <button class:danger={mode === 'delete'} class:primary={mode !== 'delete'} type="submit" disabled={busy}>{busy ? '処理中…' : mode === 'delete' ? '削除' : mode === 'create' ? '追加' : '保存'}</button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  .content { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  main {
    flex: 1;
    padding: 0 var(--space-2) var(--space-2);
    display: flex;
    align-items: stretch;
    gap: var(--space-1);
    min-width: 0;
    min-height: 0;
    overflow-x: auto;
    overflow-y: hidden;
    background: var(--color-surface);
  }
  main > :is(.empty, .deck) { flex-shrink: 0; }
  main:focus-visible { outline: 2px solid var(--color-focus); outline-offset: -2px; }
  main, .article-list {
    scrollbar-width: thin;
  }
  button, input { font: inherit; color: inherit; }
  button {
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    padding: var(--space-1) var(--space-2);
    min-height: 32px;
    font-size: 13px;
    line-height: 1.4;
    transition: background-color var(--motion-fast) var(--motion-easing);
  }
  button:where(:not(.deck-handle)):hover:enabled { background: var(--color-control-hover); }
  button:where(:not(.deck-handle)):active:enabled { background: var(--color-control-pressed); }
  button:disabled { color: var(--color-muted); opacity: 0.55; }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--color-focus); outline-offset: 2px; }
  .deck {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    width: var(--deck-width);
    min-width: 0;
    min-height: 0;
    background: var(--color-nav-surface);
    overflow: hidden;
  }
  .deck > header {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--color-control-pressed);
  }
  h2 { font-size: 14px; font-weight: 600; margin: 0 0 var(--space-2); }
  .deck > header h2 { flex: 1; min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .deck-handle { display: grid; place-items: center; flex: 0 0 24px; padding: 0; color: var(--color-muted); }
  .deck-handle.reorderable { cursor: grab; user-select: none; touch-action: none; }
  .deck.dragged .deck-handle { cursor: grabbing; }
  .deck.dragged { opacity: .55; }
  .deck:is(.drop-before, .drop-after)::after {
    content: '';
    position: absolute;
    z-index: 1;
    inset-block: 0;
    width: 3px;
    background: var(--color-focus);
    pointer-events: none;
  }
  .deck.drop-before::after { inset-inline-start: 0; }
  .deck.drop-after::after { inset-inline-end: 0; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .deck-menu-trigger { display: grid; place-items: center; width: 32px; flex: 0 0 32px; padding: 0; }
  .deck-menu-trigger:has(+ :popover-open) { background: var(--color-selected); }
  .deck-menu {
    inset: auto;
    position-area: block-end span-inline-start;
    position-try-fallbacks: flip-block, flip-inline;
    align-self: start;
    justify-self: end;
    margin: var(--space-1) 0 0;
    padding: var(--space-1);
    min-width: 132px;
    border: 1px solid var(--color-control-pressed);
    border-radius: var(--radius-control);
    background: var(--color-panel-surface);
    color: var(--color-text);
    box-shadow: 0 4px 12px var(--color-overlay);
  }
  .deck-menu:popover-open { display: grid; }
  .deck-menu-separator {
    margin: var(--space-1) calc(-1 * var(--space-1));
    border: 0;
    border-block-start: 1px solid var(--color-control-pressed);
  }
  .deck-menu button {
    min-height: var(--menu-item-height);
    padding-block: 0;
    text-align: start;
  }
  .deck-menu .delete-action { color: var(--color-danger-text); }
  .empty { color: var(--color-muted); padding: var(--space-3); max-width: 100%; }
  .empty button { display: inline-flex; align-items: center; gap: var(--space-1); }
  .notice { padding: var(--space-3); font-size: 13px; overflow-wrap: anywhere; }
  .article-list { list-style: none; margin: 0; padding: 0 0 var(--space-3); overflow-wrap: anywhere; overflow-y: auto; }
  .article-row { position: relative; padding: var(--space-3); line-height: 1.4; }
  .article-row:hover { background: var(--color-control-hover); }
  .article-trigger { position: absolute; inset: 0; min-height: 0; border-radius: 0; padding: 0; cursor: pointer; }
  .article-trigger:hover:enabled { background: transparent; }
  .article-trigger:focus-visible { outline-offset: -2px; }
  .article-list li + li { border-top: 1px solid var(--color-control-pressed); }
  .article-title { font-size: 14px; font-weight: 700; margin: var(--space-2) 0 0; }
  .article-title a { position: relative; color: inherit; text-decoration: none; }
  .article-title a:is(:hover, :focus-visible) { text-decoration: underline; }
  .article-meta { display: flex; align-items: baseline; gap: var(--space-2); color: var(--color-muted); font-size: 12px; }
  .article-source-icon { display: flex; flex: 0 0 14px; align-self: flex-start; margin-top: 2px; }
  .article-source-icon img { object-fit: contain; }
  .article-source { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .article-meta time { flex-shrink: 0; white-space: nowrap; }
  .article-preview {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    color: color-mix(in srgb, var(--color-muted) 80%, var(--color-text));
    font-size: 13px;
    margin: var(--space-1) 0 0;
  }
  .article-empty { padding: var(--space-2) var(--space-3) 0; margin: 0; color: var(--color-muted); font-size: 13px; text-align: center; }
  dialog { width: 360px; max-width: calc(100vw - 2 * var(--space-3)); max-height: calc(100vh - 2 * var(--space-3)); padding: var(--space-4); border: 1px solid var(--color-control-pressed); border-radius: var(--radius-control); color: var(--color-text); background: var(--color-panel-surface); }
  dialog::backdrop { background: var(--color-overlay); }
  .article-dialog { width: 640px; overflow-wrap: anywhere; }
  .article-dialog-header { display: flex; align-items: start; justify-content: space-between; gap: var(--space-3); margin-bottom: var(--space-2); }
  .article-dialog h2 { margin: 0; font-size: 18px; font-weight: 600; line-height: 1.5; }
  .article-dialog-header button { display: grid; place-items: center; width: 32px; padding: 0; }
  .article-dialog-header svg { width: 12px; height: 12px; fill: none; stroke: currentColor; }
  .article-dialog .article-meta { flex: 1; min-width: 0; padding-block: var(--space-1); }
  .article-dialog .article-source { white-space: normal; }
  .article-dialog > p {
    margin: var(--space-4) 0 0;
    color: color-mix(in srgb, var(--color-text) 55%, var(--color-muted));
    font-size: 14px;
    line-height: 1.8;
  }
  .article-dialog-footer {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-control-pressed);
    text-align: end;
  }
  .article-dialog-footer a {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    color: color-mix(in srgb, var(--color-text) 55%, var(--color-muted));
    font-size: 14px;
  }
  form { display: grid; gap: var(--space-2); }
  label, small { font-size: 12px; }
  small { color: var(--color-muted); }
  input { width: 100%; min-width: 0; padding: var(--space-2); border: 1px solid var(--color-muted); border-radius: var(--radius-control); background: var(--color-surface); }
  .dialog-actions { display: flex; justify-content: flex-end; gap: var(--space-2); margin-top: var(--space-2); }
  :is(.dialog-actions, .feed-row, .empty) button { padding-inline: var(--space-3); font-weight: 600; }
  .primary {
    background: var(--color-primary);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 12%);
  }
  .primary:enabled { color: var(--color-on-primary); }
  .primary:hover:enabled { background: var(--color-primary-hover); }
  .primary:active:enabled { background: var(--color-primary-pressed); }
  .primary:disabled { background: var(--color-selected); box-shadow: none; }
  .danger { background: var(--color-close-hover); color: var(--color-on-danger); }
  .danger:hover:enabled { background: var(--color-close-pressed); }
  .confirmation, .error { font-size: 13px; overflow-wrap: anywhere; margin: 0; }
  .error { color: var(--color-danger-text); }
  .feed-row { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: var(--space-2); align-items: center; }
  .feed-list { display: grid; gap: var(--space-1); padding: 0; list-style: none; }
  .feed-list, .feed-status { margin: var(--space-2) 0 0; font-size: 13px; overflow-wrap: anywhere; }
  dialog h2 { overflow-wrap: anywhere; }
</style>
