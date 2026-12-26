<script lang="ts">
  import GetApp from './GetApp.svelte';
  import Guide from './Guide.svelte';
  import PhoneArt from './PhoneArt.svelte';
  import Tether from './Tether.svelte';
  import * as backend from './lib/backend';
  import { t } from './lib/text';

  type Props = { issue: backend.Issue; qr: backend.View['qr']; cable: boolean; onother: () => void };
  let { issue, qr, cable, onother }: Props = $props();

  let getting = $state(false);
  let tethering = $state(false);
  const phone = $derived(issue.phone ?? 'Android');

  const words = $derived.by(() => {
    const table: Record<string, [string, string]> = {
      unauthorized: [t.allow_title, t.allow_body],
      debugging_off: [t.debugging_title, t.debugging_body(phone)],
      offline: [t.offline_title, t.offline_body(phone)],
      no_permission: [t.rights_title, t.rights_body],
      app_missing: [t.missing_title, t.missing_body(phone)],
      several: [t.several_title, t.several_body],
      app_closed: [t.closed_title, t.closed_body],
      no_answer: [t.closed_title, t.closed_body],
      version: [t.version_title, t.version_body],
      busy: [t.busy_title, t.busy_body],
      camera_in_use: [t.in_use_title, t.in_use_body],
      permission: [t.permission_title, t.permission_body],
      camera_error: [t.broken_title, t.broken_body],
      no_lens: [t.no_lens_title, t.no_lens_body],
    };
    return table[issue.code] ?? ([t.unknown_title, t.unknown_body] as const);
  });
</script>

<Guide
  title={words[0]}
  body={words[1]}
  detail={issue.detail}
  steps={issue.code === 'unauthorized' ? t.allow_steps(phone) : undefined}
  now={2}
  todo={issue.code === 'debugging_off' ? t.debugging_steps : undefined}
>
  {#snippet actions()}
    {#if issue.code === 'unauthorized'}
      <button class="primary" onclick={backend.askAgain}>{t.allow_again}</button>
    {:else if issue.code === 'app_missing'}
      <button class="primary" onclick={() => (getting = true)}>{t.get_app}</button>
    {:else if issue.code === 'app_closed' || issue.code === 'no_answer'}
      <button class="primary" onclick={backend.retry}>{t.open_on_phone}</button>
    {:else if issue.code === 'version'}
      <button class="primary" onclick={() => backend.open('project')}>{t.version_get}</button>
    {:else if issue.code === 'several'}
      {#each issue.devices as device (device.serial)}
        <button onclick={() => backend.pick(device.serial)}>{device.name} <span class="soft">{device.serial}</span></button>
      {/each}
    {:else if words[0] === t.unknown_title}
      <button class="primary" onclick={backend.retry}>{t.try_again}</button>
    {/if}
    {#if issue.code === 'debugging_off' || issue.code === 'unauthorized'}
      <button onclick={() => (tethering = true)}>{t.tether}</button>
    {/if}
    {#if cable}<button onclick={onother}>{t.other_way}</button>{/if}
  {/snippet}
  {#snippet art()}
    <PhoneArt kind={issue.code === 'unauthorized' ? 'allow' : issue.code === 'debugging_off' ? 'debugging' : 'app'} />
  {/snippet}
</Guide>

{#if tethering}<Tether {qr} onclose={() => (tethering = false)} />{/if}
{#if getting}<GetApp onclose={() => (getting = false)} />{/if}
