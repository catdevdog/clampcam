<script lang="ts">
  import Dialog from './Dialog.svelte';
  import Qr from './Qr.svelte';
  import { pair, type View } from './lib/backend';
  import { t } from './lib/text';

  let { qr, onclose }: { qr: View['qr']; onclose: () => void } = $props();

  $effect(() => {
    void pair(true);
    return () => void pair(false);
  });
</script>

<Dialog title={t.tether_title} {onclose}>
  <ol>
    {#each t.tether_steps as step (step)}<li>{step}</li>{/each}
  </ol>
  <Qr code={qr} label={t.wifi_code} />
  <p>{t.tether_warning}</p>
  <div class="row"><button onclick={onclose}>{t.close}</button></div>
</Dialog>

<style>
  ol {
    display: grid;
    gap: 8px;
    margin: 0;
    padding-left: 24px;
  }
</style>
