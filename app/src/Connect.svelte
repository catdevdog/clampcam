<script lang="ts">
  import Dialog from './Dialog.svelte';
  import GetApp from './GetApp.svelte';
  import Qr from './Qr.svelte';
  import * as backend from './lib/backend';
  import { t } from './lib/text';

  let { view, onhelp }: { view: backend.View; onhelp: () => void } = $props();

  let dialog = $state<'address' | 'app' | null>(null);
  let address = $state('');
  let trying = $state(false);
  let error = $state('');

  $effect(() => {
    void backend.pair(true);
    return () => void backend.pair(false);
  });

  const cable = $derived.by(() => {
    switch (view.usb?.code) {
      case 'opening':
        return t.cable_opening(view.usb.phone ?? '');
      case 'debugging_off':
        return t.cable_debugging;
      case undefined:
      case 'no_device':
        return t.cable_waiting;
      default:
        return t.cable_problem;
    }
  });
  const waiting = $derived(!view.usb || view.usb.code === 'no_device');
  const helpful = $derived(!waiting && view.usb?.code !== 'opening');

  const wifi = $derived.by(() => {
    const phone = view.wifi?.phone ?? view.phones.map((p) => p.name).join(', ');
    switch (view.wifi?.code) {
      case 'none_registered':
        return null;
      case 'not_registered':
        return t.wifi_not_registered(phone);
      case 'busy':
        return t.wifi_busy(phone);
      case 'app_closed':
        return t.wifi_closed(phone);
      case 'version':
        return t.wifi_version(phone);
      default:
        return view.phones.length ? t.wifi_finding(phone) : null;
    }
  });

  async function connect(event: SubmitEvent) {
    event.preventDefault();
    trying = true;
    error = '';
    try {
      await backend.connectTo(address);
      dialog = null;
    } catch (code) {
      error = t.address_errors[String(code)] ?? String(code);
    } finally {
      trying = false;
    }
  }
</script>

<main>
  <h1>{t.connect_title}</h1>
  <p class="intro soft">{t.connect_body}</p>
  <div class="cards">
    <section aria-labelledby="cable">
      <svg role="img" aria-label={t.cable_art} viewBox="0 0 560 300" preserveAspectRatio="xMidYMax slice">
        <path d="M0 236h560v64H0z" fill="#C6C6C1" />
        <path d="M-20 34h214a10 10 0 0 1 10 10v166H-20z" fill="#2B2B2A" /><path d="M-20 48h206a4 4 0 0 1 4 4v148H-20z" fill="#5F7F87" />
        <path d="M-20 210h250l22 20a8 8 0 0 1-6 14H-20z" fill="#9B9B97" /><path d="M-20 230h272v6a8 8 0 0 1-8 8H-20z" fill="#7A7A76" />
        <path d="M-20 244h270v8H-20z" fill="#A9A9A4" />
        <path d="M270 235h14c70 0 40 40 96 40h18c34 0 24-26 24-47" fill="none" stroke="#161616" stroke-width="6" stroke-linecap="round" />
        <path d="M248 229h26v12h-26z" fill="#161616" />
        <rect x="374" y="24" width="96" height="190" rx="14" fill="#1E1E1D" /><rect x="380" y="30" width="84" height="178" rx="9" fill="#5F7F87" />
        <path d="M392 208v-14c0-24 12-36 30-36s30 12 30 36v14z" fill="#D8A13E" /><path d="M403 118c0-20 8-28 19-28s19 8 19 28c0 26-4 40-19 40s-19-14-19-40z" fill="#EBB592" /><path d="M399 126c-4-30 6-46 23-46s27 16 23 46c-4-14-10-22-23-22s-19 8-23 22z" fill="#2B211F" />
        <path d="M366 214h112v8a6 6 0 0 1-6 6H372a6 6 0 0 1-6-6z" fill="#3A3A38" /><path d="M408 228h8v8h-8zM436 228h8v8h-8z" fill="#3A3A38" /><path d="M384 236h80v6h-80z" fill="#3A3A38" />
      </svg>
      <div class="words">
        <h2 id="cable">{t.cable}</h2>
        {#if view.usb?.code === 'adb_missing'}
          <p class="soft">{t.tools_missing}</p>
          <div class="row foot">
            {#if view.download === 'running'}
              <strong role="status">{t.tools_running}</strong>
            {:else}
              <button onclick={backend.download}>{t.tools_get}</button>
              <button class="link" onclick={() => backend.open('sdk_terms')}>{t.tools_terms}</button>
            {/if}
          </div>
          {#if view.download === 'failed'}<p role="alert">{t.tools_failed}</p>{/if}
        {:else}
          <p class="soft">{waiting ? `${t.cable_body} ${t.cable_nothing}` : t.cable_body}</p>
          <div class="row foot">
            <strong role="status">{cable}</strong>
            {#if helpful}<button onclick={onhelp}>{t.show_how}</button>{/if}
          </div>
        {/if}
      </div>
    </section>
    <section aria-labelledby="wifi">
      <div class="code"><Qr code={view.qr} label={t.wifi_code} /></div>
      <div class="words">
        <h2 id="wifi">{t.wifi}</h2>
        <p class="soft">{t.wifi_body}{view.phones.length ? ` ${t.wifi_again}` : ''}</p>
        <div class="row foot">
          {#if wifi}<strong role="status">{wifi}</strong>{/if}
          <button onclick={() => (dialog = 'address')}>{t.by_address}</button>
        </div>
      </div>
    </section>
  </div>
  <div class="row">
    <span>{t.no_app}</span>
    <button onclick={() => (dialog = 'app')}>{t.get_app}</button>
  </div>
</main>

{#if dialog === 'address'}
  <Dialog title={t.by_address} onclose={() => (dialog = null)}>
    <form onsubmit={connect}>
      <label for="address">{t.address}</label>
      <input
        id="address"
        bind:value={address}
        autocomplete="off"
        spellcheck="false"
        aria-describedby="address-help"
        aria-invalid={error !== ''}
      />
      <p id="address-help" class="soft">{t.address_help}</p>
      <p role="alert" class="error">{error}</p>
      <div class="row">
        <button class="primary" disabled={trying}>{trying ? t.connecting : t.connect}</button>
        <button type="button" onclick={() => (dialog = null)}>{t.cancel}</button>
      </div>
    </form>
  </Dialog>
{:else if dialog === 'app'}
  <GetApp onclose={() => (dialog = null)} />
{/if}

<style>
  main {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-height: 0;
    padding: 32px 48px 24px;
    overflow: auto;
  }
  .intro {
    margin-top: -14px;
    font-size: 16px;
  }
  .cards {
    flex: 1 0 auto;
    display: grid;
    grid-template: 1fr auto / 1fr 1fr;
    gap: 0 24px;
    min-height: 400px;
  }
  /* 두 칸의 그림 높이를 글의 길이와 관계없이 맞춤. */
  section {
    display: grid;
    grid-template-rows: subgrid;
    grid-row: span 2;
    min-width: 0;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--face);
    overflow: hidden;
  }
  section > svg,
  .code {
    width: 100%;
    height: 100%;
    min-height: 236px;
    /* 그림은 밝은 바탕에 맞춰 그렸으므로 테마를 따르지 않음. */
    background: #dadad6;
  }
  .code {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    background: var(--art);
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 172px;
    padding: 18px 22px 20px;
  }
  .foot {
    min-height: 44px;
    margin-top: auto;
    padding-top: 10px;
  }
  strong {
    font-weight: 600;
    word-break: keep-all;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  form .row {
    margin-top: 8px;
  }
  label {
    font-weight: 600;
  }
  input {
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--edge);
    border-radius: 6px;
    background: var(--bg);
  }
  .error {
    font-weight: 600;
  }
  .error:empty {
    display: none;
  }
  @media (prefers-color-scheme: dark) {
    section > svg {
      filter: brightness(0.8);
    }
  }
  @media (max-height: 680px) {
    main {
      gap: 10px;
      padding: 14px 32px 12px;
    }
    h1 {
      font-size: 26px;
    }
    .intro {
      margin-top: -8px;
    }
    .cards {
      column-gap: 16px;
      min-height: 0;
    }
    section > svg,
    .code {
      min-height: 164px;
    }
    .code > :global(.qr) {
      /* 창이 가장 작을 때 152px이고, 남는 높이만큼 커짐. */
      width: max(152px, 100vh - 408px) !important;
    }
    .words {
      min-height: 0;
      padding: 12px 18px;
    }
  }
</style>
