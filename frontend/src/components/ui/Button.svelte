<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = HTMLButtonAttributes & {
    variant?: 'default' | 'primary' | 'danger';
  };

  let { children, type = 'button', variant = 'default', ...attributes }: Props = $props();
</script>

<button {...attributes} {type} class:primary={variant === 'primary'} class:danger={variant === 'danger'}>
  {@render children?.()}
</button>

<style>
  button {
    font: inherit;
    color: inherit;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    padding: var(--space-1) var(--space-2);
    min-height: 32px;
    font-size: 13px;
    line-height: 1.4;
    transition: background-color var(--motion-fast) var(--motion-easing);
  }
  button:hover:enabled { background: var(--color-control-hover); }
  button:active:enabled { background: var(--color-control-pressed); }
  button:disabled { color: var(--color-muted); opacity: 0.55; }
  button:focus-visible { outline: 2px solid var(--color-focus); outline-offset: 2px; }

  .primary {
    background: var(--color-primary);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 12%);
  }
  .primary:enabled { color: var(--color-on-primary); }
  .primary:hover:enabled { background: var(--color-primary-hover); }
  .primary:active:enabled { background: var(--color-primary-pressed); }
  .primary:disabled { background: var(--color-selected); box-shadow: none; }

  .danger { background: var(--color-close-hover); }
  .danger:enabled { color: var(--color-on-danger); }
  .danger:hover:enabled { background: var(--color-close-pressed); }
</style>
