<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Navigation from './Navigation.svelte';

  type Deck = { id: number; name: string };
  let decks = $state<Deck[]>([]);
  let busy = $state(true);
  let loaded = $state(false);
  let error = $state('');
  let dialogError = $state('');
  let mode = $state<'create' | 'rename' | 'delete'>('create');
  let target = $state<Deck | null>(null);
  let name = $state('');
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
      if (mounted) { decks = result; loaded = true; }
    } catch (reason) {
      if (mounted) { error = message(reason); loaded = false; }
    } finally { if (mounted) busy = false; }
  }

  onMount(() => {
    void load();
    return () => { mounted = false; };
  });

  function focusList() { deckList?.focus(); }

  async function open(nextMode: typeof mode, deck: Deck | null = null) {
    if (busy || !loaded) return;
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    mode = nextMode;
    target = deck;
    name = deck?.name ?? '';
    dialogError = '';
    dialog.showModal();
    await tick();
    if (mode !== 'delete') { input?.focus(); input?.select(); }
  }

  function restoreFocus() {
    if (opener?.isConnected && !(opener instanceof HTMLButtonElement && opener.disabled)) opener.focus();
    else focusList();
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
            <button disabled={busy || !loaded} aria-label={`${deck.name}を削除`} onclick={() => open('delete', deck)}>削除</button>
          </div>
        </header>
      </section>
    {/each}
  </main>
</section>

<dialog bind:this={dialog} aria-labelledby="deck-dialog-title" onclose={restoreFocus} oncancel={(event) => { if (busy) event.preventDefault(); }}>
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
  .deck { width: var(--deck-width); min-width: 0; background: var(--color-nav-surface); border-radius: var(--radius-control); overflow-y: auto; }
  header { padding: var(--space-3); }
  h2 { font-size: 14px; font-weight: 600; margin: 0 0 var(--space-2); }
  .deck h2 { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .actions { display: flex; gap: var(--space-1); flex-wrap: wrap; }
  .actions button { font-size: 12px; }
  .empty { color: var(--color-muted); padding: var(--space-3); max-width: 100%; }
  .empty button { color: var(--color-text); background: var(--color-selected); }
  .notice { padding: var(--space-3); font-size: 13px; overflow-wrap: anywhere; }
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
</style>
