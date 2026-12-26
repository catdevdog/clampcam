<script lang="ts">
  import CameraArt from './CameraArt.svelte';
  import Guide from './Guide.svelte';
  import * as backend from './lib/backend';
  import { t } from './lib/text';

  let { camera, onskip }: { camera: backend.CameraState; onskip: () => void } = $props();

  let error = $state<string | null>(null);
  const code = $derived(typeof camera === 'string' ? camera : 'failed');
  const words = $derived.by(() => {
    const table: Record<string, [string, string]> = {
      missing: [t.camera_missing_title, t.camera_missing_body],
      installing: [t.camera_missing_title, t.camera_missing_body],
      outdated: [t.camera_outdated_title, t.camera_outdated_body],
      denied: [t.camera_denied_title, t.camera_denied_body],
      taken: [t.camera_taken_title, t.camera_taken_body],
      incomplete: [t.camera_incomplete_title, t.camera_incomplete_body],
      unsupported: [t.camera_unsupported_title, t.camera_unsupported_body],
    };
    return table[code] ?? ([t.camera_failed_title, t.camera_failed_body] as const);
  });
  const installable = $derived(code === 'missing' || code === 'outdated' || code === 'installing');

  async function install() {
    error = null;
    try {
      await backend.install();
    } catch (e) {
      error = t.camera_errors[String(e)] ?? String(e);
    }
  }
</script>

<Guide title={words[0]} body={words[1]} detail={typeof camera === 'string' ? null : camera.failed} {error}>
  {#snippet actions()}
    {#if installable}
      <button class="primary" disabled={code === 'installing'} onclick={install}>
        {code === 'installing' ? t.camera_installing : t.camera_install}
      </button>
      <button disabled={code === 'installing'} onclick={onskip}>{t.camera_later}</button>
    {:else}
      {#if code === 'denied'}
        <button class="primary" onclick={() => backend.open('camera_privacy')}>{t.camera_denied_open}</button>
      {/if}
      <button class={code === 'unsupported' ? 'primary' : ''} onclick={onskip}>{t.camera_skip}</button>
    {/if}
  {/snippet}
  {#snippet art()}<CameraArt />{/snippet}
</Guide>
