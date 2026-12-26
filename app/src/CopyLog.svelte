<script lang="ts">
  import { readLog } from './lib/backend';
  import { t } from './lib/text';

  let { plain = false }: { plain?: boolean } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(await readLog());
    copied = true;
  }
</script>

<div class="row">
  <button class={plain ? '' : 'link'} onclick={copy}>{t.copy_log}</button>
  <span class="soft" role="status">{copied ? t.copied : ''}</span>
</div>
