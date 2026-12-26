<script lang="ts">
  import type { Snippet } from 'svelte';

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();

  const show = (dialog: HTMLDialogElement) => {
    dialog.showModal();
  };
</script>

<dialog {@attach show} {onclose} aria-labelledby="dialog-title">
  <h2 id="dialog-title">{title}</h2>
  {@render children()}
</dialog>

<style>
  dialog {
    width: min(460px, calc(100vw - 40px));
    max-height: calc(100vh - 40px);
    padding: 24px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--face);
    color: var(--ink);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.24);
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
</style>
