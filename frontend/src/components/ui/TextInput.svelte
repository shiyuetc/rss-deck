<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'type' | 'value'> & {
    type?: 'text' | 'email' | 'password' | 'search' | 'tel' | 'url';
    value?: string;
    element?: HTMLInputElement;
  };

  let { type = 'text', value = $bindable(), element = $bindable(), ...attributes }: Props = $props();
</script>

<input {...attributes} {type} bind:value bind:this={element} />

<style>
  input {
    width: 100%;
    min-width: 0;
    padding: var(--space-2);
    border: 1px solid var(--color-muted);
    border-radius: var(--radius-control);
    background: var(--color-surface);
    font: inherit;
    color: inherit;
  }

  input:focus-visible { outline: 2px solid var(--color-focus); outline-offset: 2px; }
</style>
