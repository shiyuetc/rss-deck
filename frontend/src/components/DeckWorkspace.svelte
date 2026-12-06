<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Navigation from './Navigation.svelte';

  type Deck = { id: number; name: string };
  type Feed = { id: number; url: string };
  type Article = { deck_id: number; id: number; feed_title: string; title: string | null; summary: string | null; date: string | null };
  type RefreshResult = { status: 'saved' | 'unregistered' } | { status: 'failed'; message: string };
  let decks = $state<Deck[]>([]);
  let articles = $state(new Map<number, Article[]>());
  let refreshing = $state(false);
  let refreshNotice = $state('');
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
  let input = $state<HTMLInputElement>();
  let opener: HTMLElement | null = null;
  let mounted = true;

  const message = (reason: unknown) => typeof reason === 'string' ? reason : '操作に失敗しました。もう一度お試しください。';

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
    void load();
    return () => { mounted = false; };
  });

  function summaryText(html: string | null) {
    if (!html) return null;
    const template = document.createElement('template');
    template.innerHTML = html;
    return template.content.textContent?.replace(/\s+/g, ' ').trim() || null;
  }

  async function loadArticles() {
    articleError = '';
    try {
      const rows = await invoke<Article[]>('list_deck_articles');
      const byDeck = new Map<number, Article[]>();
      for (const row of rows) {
        row.summary = summaryText(row.summary);
        const items = byDeck.get(row.deck_id);
        if (items) items.push(row);
        else byDeck.set(row.deck_id, [row]);
      }
      if (mounted) articles = byDeck;
    } catch (reason) {
      if (mounted) articleError = message(reason);
    }
  }

  async function refreshArticles() {
    if (busy || !loaded) return;
    busy = true;
    refreshing = true;
    refreshNotice = '';
    try {
      const results = await invoke<RefreshResult[]>('refresh_feeds');
      const failures = results.filter(result => result.status === 'failed');
      const saved = results.filter(result => result.status === 'saved').length;
      const errors = [...new Set(failures.map(result => result.message))];
      refreshNotice = results.length === 0 ? '登録済みのフィードはありません。'
        : `${saved}件のフィードを更新しました。${failures.length ? ` ${failures.length}件失敗。${errors.join(' ')}` : ''}`;
      await loadArticles();
    } catch (reason) {
      refreshNotice = message(reason);
    } finally {
      refreshing = false;
      busy = false;
    }
  }

  function focusList() { deckList?.focus(); }

  async function open(nextMode: typeof mode, deck: Deck | null = null) {
    if (busy || !loaded) return;
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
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

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const trimmed = name.trim();
    if (mode !== 'delete' && (!trimmed || Array.from(trimmed).length > 100)) {
      dialogError = 'デック名は1〜100文字で入力してください。';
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

  async function move(index: number, direction: number) {
    if (busy || !loaded) return;
    const destination = index + direction;
    if (destination < 0 || destination >= decks.length) return;
    const ids = decks.map(deck => deck.id);
    [ids[index], ids[destination]] = [ids[destination], ids[index]];
    busy = true;
    error = '';
    try {
      await invoke('reorder_decks', { ids });
      await load();
    } catch (reason) {
      error = message(reason);
      loaded = false;
      busy = false;
    }
  }
</script>

<Navigation onadd={() => void open('create')} onlist={focusList} busy={busy || !loaded} />
<section class="content" aria-label="デック管理" aria-busy={busy}>
  {#if loaded && decks.length > 0}
    <div class="refresh-bar">
      <button class="primary" disabled={busy} onclick={refreshArticles}>{refreshing ? '更新中…' : 'フィードを更新'}</button>
      {#if refreshNotice}<span role="status">{refreshNotice}</span>{/if}
    </div>
  {/if}
  {#if articleError}<div class="notice" role="alert">{articleError} <button onclick={load} disabled={busy}>再読み込み</button></div>{/if}
  {#if error}
    <div class="notice" role="alert">{error} <button onclick={load} disabled={busy}>再読み込み</button></div>
  {/if}
  <main bind:this={deckList} aria-label="デック一覧" tabindex="-1">
    {#if !loaded && busy}
      <p class="empty" role="status">読み込み中…</p>
    {:else if loaded && decks.length === 0}
      <div class="empty"><p>デックがありません</p><button onclick={() => open('create')} disabled={busy}>デックを追加</button></div>
    {/if}
    {#each decks as deck, index (deck.id)}
      <section class="deck" aria-label={deck.name}>
        <header>
          <h2 title={deck.name}>{deck.name}</h2>
          <div class="actions">
            <button title="左へ移動" aria-label={`${deck.name}を左へ移動`} disabled={busy || !loaded || index === 0} onclick={() => move(index, -1)}>←</button>
            <button title="右へ移動" aria-label={`${deck.name}を右へ移動`} disabled={busy || !loaded || index === decks.length - 1} onclick={() => move(index, 1)}>→</button>
            <button disabled={busy || !loaded} aria-label={`${deck.name}の名前を変更`} onclick={() => open('rename', deck)}>名前変更</button>
            <button disabled={busy || !loaded} aria-label={`${deck.name}のフィードを管理`} onclick={() => open('feeds', deck)}>フィード管理</button>
            <button disabled={busy || !loaded} aria-label={`${deck.name}を削除`} onclick={() => open('delete', deck)}>削除</button>
          </div>
        </header>
        {#if articles.get(deck.id)?.length}
          <ul class="article-list" aria-label={`${deck.name}の記事`}>
            {#each articles.get(deck.id) ?? [] as item (item.id)}
              <li>
                <h3>{item.title || '無題の記事'}</h3>
                <div class="article-meta">
                  <span>{item.feed_title}</span>
                  {#if item.date}<time datetime={item.date}>{new Date(item.date).toLocaleDateString('ja-JP')}</time>{/if}
                </div>
                {#if item.summary}<p>{item.summary}</p>{/if}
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
        <input bind:this={input} id="deck-name" bind:value={name} required disabled={busy} autocomplete="off" aria-describedby="name-hint" />
        <small id="name-hint">1〜100文字</small>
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
    padding: var(--space-3);
    display: flex;
    align-items: stretch;
    gap: var(--space-3);
    min-width: 0;
    min-height: 0;
    overflow-x: auto;
    overflow-y: hidden;
    background: var(--color-surface);
  }
  main > :is(.empty, .deck) { flex-shrink: 0; }
  main:focus-visible { outline: 2px solid var(--color-focus); outline-offset: -2px; }
  button, input { font: inherit; color: inherit; }
  button { border: 0; border-radius: var(--radius-control); background: transparent; padding: var(--space-1) var(--space-2); min-height: 32px; }
  button:hover:enabled { background: var(--color-control-hover); }
  button:active:enabled { background: var(--color-control-pressed); }
  button:disabled { color: var(--color-muted); opacity: 0.55; }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--color-focus); outline-offset: 2px; }
  .deck {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    width: var(--deck-width);
    min-width: 0;
    min-height: 0;
    background: var(--color-nav-surface);
    border-radius: var(--radius-control);
    overflow: hidden;
  }
  header { padding: var(--space-3); }
  h2 { font-size: 14px; font-weight: 600; margin: 0 0 var(--space-2); }
  .deck h2 { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .actions { display: flex; gap: var(--space-1); flex-wrap: wrap; }
  .actions button { font-size: 12px; }
  .empty { color: var(--color-muted); padding: var(--space-3); max-width: 100%; }
  .empty button { color: var(--color-text); background: var(--color-selected); }
  .notice { padding: var(--space-3); font-size: 13px; overflow-wrap: anywhere; }
  .refresh-bar { display: flex; align-items: center; gap: var(--space-2); flex-wrap: wrap; padding: var(--space-2) var(--space-3) 0; font-size: 13px; }
  .article-list { list-style: none; margin: 0; padding: 0 var(--space-3) var(--space-3); overflow-wrap: anywhere; overflow-y: auto; }
  .article-list li { border-top: 1px solid var(--color-control-pressed); padding: var(--space-2) 0; }
  .article-list h3 { font-size: 14px; margin: 0 0 var(--space-1); }
  .article-meta { display: flex; flex-wrap: wrap; gap: var(--space-1) var(--space-2); color: var(--color-muted); font-size: 12px; }
  .article-list p { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; font-size: 13px; margin: var(--space-1) 0 0; }
  .article-empty { padding: 0 var(--space-3); margin: 0; color: var(--color-muted); font-size: 13px; }
  dialog { width: 360px; max-width: calc(100vw - 2 * var(--space-3)); max-height: calc(100vh - 2 * var(--space-3)); padding: var(--space-4); border: 1px solid var(--color-control-pressed); border-radius: var(--radius-control); color: var(--color-text); background: var(--color-surface); }
  dialog::backdrop { background: var(--color-overlay); }
  form { display: grid; gap: var(--space-2); }
  label, small { font-size: 12px; }
  small { color: var(--color-muted); }
  input { width: 100%; min-width: 0; padding: var(--space-2); border: 1px solid var(--color-muted); border-radius: var(--radius-control); background: var(--color-surface); }
  .dialog-actions { display: flex; justify-content: flex-end; gap: var(--space-2); margin-top: var(--space-2); }
  .primary { background: var(--color-selected); }
  .danger { background: var(--color-close-hover); color: var(--color-on-danger); }
  .danger:hover:enabled { background: var(--color-close-pressed); }
  .confirmation, .error { font-size: 13px; overflow-wrap: anywhere; margin: 0; }
  .error { color: var(--color-close-hover); }
  .feed-row { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: var(--space-2); align-items: center; }
  .feed-list { display: grid; gap: var(--space-1); padding: 0; list-style: none; }
  .feed-list, .feed-status { margin: var(--space-2) 0 0; font-size: 13px; overflow-wrap: anywhere; }
  dialog h2 { overflow-wrap: anywhere; }
</style>
