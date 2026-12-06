<script module lang="ts">
  export type RefreshStatus = {
    refreshing: boolean;
    completed: number;
    total: number;
    failed: number;
    error: boolean;
    last_updated_at: number | null;
    next_update_at: number | null;
  };
</script>

<script lang="ts">
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';

  let { status }: { status: RefreshStatus | null } = $props();
  const clock = new Intl.DateTimeFormat('ja-JP', {
    hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23',
  });
  const label = $derived(
    status?.refreshing ? `Refreshing (${status.completed}/${status.total})`
      : status?.error ? 'Refresh failed'
      : status?.failed ? `${status.failed} ${status.failed === 1 ? 'feed' : 'feeds'} failed`
      : 'Ready',
  );
</script>

{#snippet timestamp(label: string, value: number | null)}
  <span>{label}:
    {#if value !== null}
      {@const date = new Date(value)}
      <time datetime={date.toISOString()} title={date.toLocaleString('ja-JP')}>{clock.format(date)}</time>
    {:else}
      <span aria-label="未設定">—</span>
    {/if}
  </span>
{/snippet}

<footer>
  <div class="state" class:failed={status && !status.refreshing && (status.error || status.failed > 0)}
    role="status" title={label}>
    <span class="icon" class:ready={label === 'Ready'} class:spinning={status?.refreshing}>
      {#if label === 'Ready'}
        <CircleCheck size={12} aria-hidden="true" />
      {:else}
        <RotateCw size={12} aria-hidden="true" />
      {/if}
    </span>
    <span class="label">{label}</span>
  </div>
  <div class="times">
    {@render timestamp('Last refresh', status?.last_updated_at ?? null)}
    {@render timestamp('Next refresh', status?.next_update_at ?? null)}
  </div>
</footer>

<style>
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
    padding-inline: var(--space-2);
    border-top: 1px solid var(--color-border);
    background: var(--color-nav-surface);
    color: color-mix(in srgb, var(--color-muted) 80%, var(--color-text));
    font-size: 12px;
    white-space: nowrap;
  }
  .state, .times { display: flex; align-items: center; gap: var(--space-1); }
  .state { min-width: 0; }
  .label { overflow: hidden; text-overflow: ellipsis; }
  .failed { color: var(--color-danger-text); }
  .times { flex-shrink: 0; gap: var(--space-2); font-variant-numeric: tabular-nums; }
  .icon { display: flex; flex-shrink: 0; }
  .ready { color: var(--color-success-text); }
  .spinning { animation: spin 900ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) {
    .spinning { animation: none; }
  }
</style>
