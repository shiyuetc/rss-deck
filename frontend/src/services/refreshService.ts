import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { RefreshResult, RefreshStatus } from '../types/refresh';

export function refreshFeeds() {
  return invoke<RefreshResult[]>('refresh_feeds');
}

export function subscribeToRefresh({ onStatus, onResults }: {
  onStatus: (status: RefreshStatus) => void;
  onResults: (results: RefreshResult[]) => void;
}) {
  let active = true;
  let receivedStatus = false;
  const listeners: UnlistenFn[] = [];

  async function remove(unlisten: UnlistenFn) {
    try {
      await unlisten();
    } catch (reason) {
      console.error('更新通知の登録を解除できませんでした。', reason);
    }
  }

  function keep(unlisten: UnlistenFn) {
    if (active) listeners.push(unlisten);
    else void remove(unlisten);
  }

  const ready = listen<RefreshResult[]>('feeds-refreshed', ({ payload }) => {
    if (active) onResults(payload);
  }).then(keep, reason => {
    if (active) console.error('自動更新の通知を登録できませんでした。', reason);
  });

  async function watchStatus() {
    try {
      keep(await listen<RefreshStatus>('feed-refresh-status', ({ payload }) => {
        if (!active) return;
        receivedStatus = true;
        onStatus(payload);
      }));
    } catch (reason) {
      if (active) console.error('更新状態の通知を登録できませんでした。', reason);
    }
    if (!active || receivedStatus) return;
    try {
      const snapshot = await invoke<RefreshStatus>('get_refresh_status');
      if (active && !receivedStatus) onStatus(snapshot);
    } catch (reason) {
      if (active) console.error('更新状態を取得できませんでした。', reason);
    }
  }

  void watchStatus();
  return {
    ready,
    stop() {
      active = false;
      for (const unlisten of listeners.splice(0)) void remove(unlisten);
    },
  };
}
