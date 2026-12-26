<script lang="ts">
  import Dialog from './Dialog.svelte';
  import Qr from './Qr.svelte';
  import { appCode, open } from './lib/backend';
  import { t } from './lib/text';

  let { onclose }: { onclose: () => void } = $props();
</script>

<Dialog title={t.get_app_title} {onclose}>
  <p class="soft">{t.get_app_body}</p>
  {#await appCode()}
    <Qr code={null} label={t.get_app_code} />
  {:then code}
    <Qr {code} label={t.get_app_code} />
  {/await}
  <div class="row">
    <button class="primary" onclick={onclose}>{t.close}</button>
    <button onclick={() => open('project')}>{t.project}</button>
  </div>
</Dialog>
