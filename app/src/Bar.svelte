<script lang="ts">
  import type { Tick, View } from './lib/backend';
  import { t } from './lib/text';

  type Props = { view: View; tick: Tick | null; settings: boolean; onsettings: () => void };
  let { view, tick, settings, onsettings }: Props = $props();

  let now = $state(Date.now());
  $effect(() => {
    if (view.since === null) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });

  const video = $derived(view.phase === 'linked' ? (view.link?.state ?? null) : null);
  const battery = $derived(view.link?.battery ?? null);
  const batteryText = $derived(battery && t.battery(battery.level, battery.charging));
  const live = $derived(view.since !== null && view.phase === 'linked');
  const status = $derived.by(() => {
    if (view.phase === 'stopped') return t.stopped;
    if (view.phase === 'lost') return t.reconnecting;
    if (view.link && !view.link.state) return t.opening_camera;
    if (live) return t.live;
    return view.link && view.camera !== 'ready' ? t.preview_only : t.off;
  });

  function clock(ms: number) {
    const s = Math.max(0, Math.floor(ms / 1000));
    const two = (n: number) => String(n).padStart(2, '0');
    const h = Math.floor(s / 3600);
    const m = Math.floor(s / 60) % 60;
    return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
  }
</script>

<header>
  <div class={['tally', { live }]}>
    <span role="status">{status}</span>
    {#if live && view.since !== null}<span role="timer" aria-live="off">{clock(now - view.since)}</span>{/if}
  </div>
  <div class="facts">
    {#if view.link}
      <strong>{view.link.phone}</strong>
      {#if view.phase === 'linked'}
        <span class="path">
          {#if view.link.route === 'wifi'}
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M1.5 6.5a11 11 0 0 1 15 0M4 9.5a7.2 7.2 0 0 1 10 0M6.6 12.4a3.5 3.5 0 0 1 4.8 0" /><circle cx="9" cy="15" r="1" fill="currentColor" stroke="none" /></svg>
            {t.over_wifi}
          {:else}
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M6 1.5v4M12 1.5v4M4 5.5h10v3.5a5 5 0 0 1-10 0zM9 14v3" /></svg>
            {view.link.route === 'tether' ? t.over_tether : t.over_usb}
          {/if}
        </span>
        {#if battery}
          <span class="battery" role="img" aria-label={batteryText} title={batteryText}>
            <svg width="24" height="18" viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.7"><rect x="1" y="3.5" width="19" height="11" rx="2.5" /><path d="M22.6 7v4" />{#if battery.charging}<path d="M11.8 5.2 7.6 9.7h2.6l-1 3.1 4.2-4.5h-2.6z" fill="currentColor" stroke="none" />{:else}<rect x="3.4" y="5.9" width={(14.2 * battery.level) / 100} height="6.2" fill="currentColor" stroke="none" />{/if}</svg>
            {battery.level}%
          </span>
        {/if}
      {/if}
      {#if video}
        <span class="soft">{video.width}×{video.height}, {video.fps}fps</span>
        {#if tick?.latency != null}<span class="soft" title={t.latency_help}>{t.latency(Math.round(tick.latency))}</span>{/if}
      {/if}
    {:else if view.usb?.phone}
      <strong>{view.usb.phone}</strong>
    {:else}
      <span class="soft">{t.no_phone}</span>
    {/if}
  </div>
  <button class="settings" onclick={onsettings}>{settings ? t.close : t.settings}</button>
</header>

<style>
  header {
    flex: none;
    display: flex;
    min-height: 56px;
    border-bottom: 1px solid var(--line);
    background: var(--face);
  }
  .tally {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 168px;
    padding: 0 20px;
    background: var(--idle);
    font-size: 16px;
    font-weight: 600;
  }
  .live {
    background: var(--live);
    color: var(--live-ink);
  }
  .facts {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 20px;
    min-width: 0;
    padding: 8px 20px;
  }
  strong {
    font-weight: 600;
  }
  .path,
  .battery {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .settings {
    padding: 0 24px;
    border: 0;
    border-left: 1px solid var(--line);
    border-radius: 0;
  }
  .settings:focus-visible {
    outline-offset: -4px;
  }
</style>
