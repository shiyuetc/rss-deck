import { refreshFeeds, subscribeToRefresh } from '../services/refreshService';
import type { RefreshResult, RefreshStatus } from '../types/refresh';
import { deckStore } from './deck.svelte';

let subscription: ReturnType<typeof subscribeToRefresh> | undefined;
let ready = $state(false);
let status = $state.raw<RefreshStatus | null>(null);
let results = $state.raw<readonly RefreshResult[] | null>(null);
let error = $state('');
let manualPhase = $state<'refreshing' | 'reloading' | null>(null);

function publishResults(next: RefreshResult[]) {
  results = next;
  const failures = next.filter(result => result.status === 'failed');
  const messages = [...new Set(failures.map(result => result.message))];
  error = failures.length > 0
    ? `${failures.length}件のフィードを更新できませんでした。${messages.join(' ')}`
    : '';
}

export const refreshStore = {
  get ready() { return ready; },
  get status() { return status; },
  get results() { return results; },
  get error() { return error; },
  get manualPending() { return manualPhase !== null; },
  start() {
    if (subscription) return;
    const connection = subscribeToRefresh({ onStatus: next => { status = next; }, onResults: publishResults });
    subscription = connection;
    void connection.ready.then(() => { if (subscription === connection) ready = true; });
    return () => {
      if (subscription !== connection) return;
      connection.stop();
      subscription = undefined;
      ready = false;
      status = null;
      results = null;
      error = '';
      manualPhase = null;
    };
  },
  async refresh() {
    const connection = subscription;
    if (!connection || manualPhase || status?.refreshing || deckStore.decks.length === 0) return;
    manualPhase = 'refreshing';
    error = '';
    try {
      const next = await refreshFeeds();
      if (subscription !== connection) return;
      manualPhase = 'reloading';
      publishResults(next);
    } catch (reason) {
      if (subscription !== connection) return;
      error = typeof reason === 'string' ? reason : '操作に失敗しました。もう一度お試しください。';
      manualPhase = null;
    }
  },
  finishArticleReload(reloadedResults: readonly RefreshResult[] | null) {
    if (manualPhase === 'reloading' && reloadedResults === results) manualPhase = null;
  },
};
