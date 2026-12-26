<script lang="ts">
  import CopyLog from './CopyLog.svelte';
  import Qr from './Qr.svelte';
  import * as backend from './lib/backend';
  import { t } from './lib/text';

  let { view }: { view: backend.View } = $props();

  let pairing = $state(false);
  let failed = $state(false);
  let cameraError = $state('');
  const s = $derived(view.settings);
  const lens = $derived(view.link?.lenses.find((l) => l.id === view.link?.state?.lens));
  const camera = $derived(typeof view.camera === 'string' ? view.camera : 'failed');

  $effect(() => {
    if (!pairing) return;
    void backend.pair(true);
    return () => void backend.pair(false);
  });
  // 등록이 끝나면 코드를 닫음.
  let count = -1;
  $effect(() => {
    if (count >= 0 && view.phones.length > count) pairing = false;
    count = view.phones.length;
  });

  async function change(part: Partial<backend.Settings>) {
    try {
      await backend.changeSettings({ ...s, ...part });
      failed = false;
    } catch {
      failed = true;
    }
  }
  async function manage(work: () => Promise<void>) {
    cameraError = '';
    try {
      await work();
    } catch (e) {
      cameraError = t.camera_errors[String(e)] ?? String(e);
    }
  }
</script>

{#snippet choose(label: string, options: [string, boolean, Partial<backend.Settings>][])}
  <div class="line" role="group" aria-label={label}>
    <span>{label}</span>
    <div class="choices">
      {#each options as [name, on, part] (name)}
        <button aria-pressed={on} onclick={() => change(part)}>{name}</button>
      {/each}
    </div>
  </div>
{/snippet}

<main>
  <h1>{t.settings}</h1>
  <p role="alert" class="error">{failed ? t.save_failed : ''}</p>

  <section aria-labelledby="s-video">
    <h2 id="s-video">{t.video_settings}</h2>
    <div>
      {@render choose(t.size, [
        ['1920×1080', s.height === 1080, { width: 1920, height: 1080 }],
        ['1280×720', s.height === 720, { width: 1280, height: 720 }],
      ])}
      {@render choose(t.rate, [
        ['30', s.fps === 30, { fps: 30 }],
        ['60', s.fps === 60, { fps: 60 }],
      ])}
      {#if lens && lens.max_fps < s.fps}<p class="soft">{t.rate_limit(lens.max_fps)}</p>{/if}
      {@render choose(
        t.bitrate,
        [4, 8, 16].map((n) => [`${n} Mbps`, s.mbps === n, { mbps: n }]),
      )}
      <p class="soft">{t.bitrate_help}</p>
    </div>
  </section>

  <section aria-labelledby="s-start">
    <h2 id="s-start">{t.start_settings}</h2>
    <div>
      <label class="check">
        <input type="checkbox" checked={s.auto} onchange={(e) => change({ auto: e.currentTarget.checked })} />
        {t.auto}
      </label>
      <p class="soft">{t.auto_help}</p>
    </div>
  </section>

  <section aria-labelledby="s-phones">
    <h2 id="s-phones">{t.phones}</h2>
    <div>
      {#if view.phones.length}
        <ul>
          {#each view.phones as phone (phone.id)}
            <li class="line">
              <span>{phone.name}</span>
              <button aria-label={t.forget_label(phone.name)} onclick={() => backend.forget(phone.id)}>{t.forget}</button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="soft">{t.phones_none}</p>
      {/if}
      {#if pairing}
        <p>{t.phones_added}</p>
        <Qr code={view.qr} label={t.wifi_code} size={200} />
        <button onclick={() => (pairing = false)}>{t.cancel}</button>
      {:else}
        <button onclick={() => (pairing = true)}>{t.phones_add}</button>
      {/if}
    </div>
  </section>

  <section aria-labelledby="s-camera">
    <h2 id="s-camera">{t.camera_settings}</h2>
    <div>
      <p role="status">{t.camera_status[camera]}</p>
      <p role="alert" class="error">{cameraError}</p>
      {#if camera === 'missing' || camera === 'outdated'}
        <button onclick={() => manage(backend.install)}>{t.camera_install}</button>
      {:else if camera === 'denied'}
        <button onclick={() => backend.open('camera_privacy')}>{t.camera_denied_open}</button>
      {/if}
      {#if camera === 'ready' || camera === 'outdated'}
        <button onclick={() => manage(backend.uninstall)}>{t.forget}</button>
      {/if}
    </div>
  </section>

  <section aria-labelledby="s-about">
    <h2 id="s-about">{t.about}</h2>
    <div>
      <p>{t.version(view.version)}</p>
      <div class="row">
        <CopyLog plain />
        <button onclick={() => backend.open('project')}>{t.project}</button>
      </div>
    </div>
  </section>
</main>

<style>
  main {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 32px 48px 40px;
    overflow: auto;
  }
  h1 {
    margin-bottom: 12px;
  }
  section {
    display: grid;
    grid-template-columns: 200px minmax(0, 560px);
    gap: 24px;
    padding: 24px 0;
    border-top: 1px solid var(--line);
  }
  h2 {
    font-size: 16px;
    line-height: 44px;
  }
  section > div {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    width: 100%;
  }
  ul {
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li + li {
    margin-top: 10px;
  }
  p {
    line-height: 1.5;
  }
  section > div > p:first-child {
    line-height: 44px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    cursor: pointer;
  }
  .check input {
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: var(--ink);
  }
  .error {
    font-weight: 600;
  }
  .error:empty {
    display: none;
  }
</style>
