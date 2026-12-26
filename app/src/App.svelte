<script lang="ts">
  import Bar from './Bar.svelte';
  import Camera from './Camera.svelte';
  import Connect from './Connect.svelte';
  import Dialog from './Dialog.svelte';
  import Live from './Live.svelte';
  import Settings from './Settings.svelte';
  import Trouble from './Trouble.svelte';
  import * as backend from './lib/backend';
  import { t } from './lib/text';

  let view = $state.raw<backend.View | null>(null);
  let tick = $state.raw<backend.Tick | null>(null);
  let fatal = $state<string | null>(null);
  let settings = $state(false);
  let quitting = $state(false);
  let cameraSkipped = $state(false);
  /** 케이블 문제를 두고 다른 방법을 고름. */
  let cableSkipped = $state<string | null>(null);
  /** 등록한 폰이 있어도 케이블 문제를 크게 보여 줌. */
  let cableHelp = $state(false);

  void backend
    .watch((m) => {
      if (m.t === 'view') {
        view = m.view;
        if (m.view.phase !== 'linked') tick = null;
      } else if (m.t === 'tick') tick = m;
      else quitting = true;
    })
    .catch((e) => (fatal = String(e)));

  // 케이블을 뽑거나 문제가 바뀌면 다시 알려 줌.
  $effect(() => {
    const code = view?.usb?.code ?? null;
    if (code !== cableSkipped) cableSkipped = null;
    if (code === null || code === 'no_device') cableHelp = false;
  });

  /** 연결 화면 안에서 알리는 것. */
  const SMALL = ['no_device', 'adb_missing', 'opening'];
  const issue = $derived.by(() => {
    if (!view) return null;
    if (view.stream) return { issue: view.stream, cable: false };
    const usb = view.usb;
    if (!usb || SMALL.includes(usb.code) || cableSkipped === usb.code) return null;
    // 등록한 폰을 충전만 하는 중일 수 있음.
    if (usb.code === 'debugging_off' && view.phones.length && !cableHelp) return null;
    return { issue: usb, cable: true };
  });

  const NEEDS_CAMERA = ['checking', 'ready'];
  const cameraFirst = $derived(
    view !== null && !cameraSkipped && !(typeof view.camera === 'string' && NEEDS_CAMERA.includes(view.camera)),
  );

  function answer(quit: boolean) {
    quitting = false;
    void backend.closing(quit);
  }
</script>

{#if fatal !== null}
  <main class="fatal">
    <h1>{t.start_failed}</h1>
    <p>{fatal}</p>
  </main>
{:else if view}
  <Bar {view} {tick} {settings} onsettings={() => (settings = !settings)} />
  {#if settings}
    <Settings {view} />
  {:else if cameraFirst}
    <Camera camera={view.camera} onskip={() => (cameraSkipped = true)} />
  {:else if view.link}
    <Live {view} oncamera={() => (cameraSkipped = false)} />
  {:else if issue}
    <Trouble
      {...issue}
      qr={view.qr}
      onother={() => {
        cableSkipped = issue.issue.code;
        cableHelp = false;
      }}
    />
  {:else}
    <Connect
      {view}
      onhelp={() => {
        cableSkipped = null;
        cableHelp = true;
      }}
    />
  {/if}
{/if}

{#if quitting}
  <Dialog title={t.quit_title} onclose={() => quitting && answer(false)}>
    <p class="soft">{t.quit_body}</p>
    <div class="row">
      <button class="primary" onclick={() => answer(false)}>{t.keep}</button>
      <button onclick={() => answer(true)}>{t.quit}</button>
    </div>
  </Dialog>
{/if}

<svelte:window onkeydown={(e) => e.key === 'Escape' && !document.querySelector('dialog') && (settings = false)} />

<style>
  .fatal {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 56px;
  }
</style>
