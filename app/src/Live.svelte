<script lang="ts">
  import Slider from './Slider.svelte';
  import * as backend from './lib/backend';
  import { Player } from './lib/player';
  import { t } from './lib/text';

  let { view, oncamera }: { view: backend.View; oncamera: () => void } = $props();

  let picture = $state<'waiting' | 'playing' | 'failed'>('waiting');
  const link = $derived(view.link);
  const video = $derived(link?.state ?? null);
  const lens = $derived(link?.lenses.find((l) => l.id === video?.lens) ?? null);
  const stopped = $derived(view.phase === 'stopped');
  const usable = $derived(view.phase === 'linked' && video !== null);
  const installable = $derived(view.camera === 'missing' || view.camera === 'outdated');

  /** 창이 가려져 있으면 받지 않음. */
  const play = (canvas: HTMLCanvasElement) => {
    const player = new Player(canvas, (s) => (picture = s));
    const follow = () => (document.hidden ? player.close() : player.open());
    follow();
    document.addEventListener('visibilitychange', follow);
    return () => {
      document.removeEventListener('visibilitychange', follow);
      player.close();
    };
  };

  const names = $derived.by(() => {
    const count: Record<string, number> = {};
    return (link?.lenses ?? []).map((l) => {
      const name = { front: t.front, back: t.back }[l.facing] ?? t.external;
      const n = (count[name] = (count[name] ?? 0) + 1);
      return { id: l.id, name: n > 1 ? `${name} ${n}` : name };
    });
  });

  const note = $derived.by(() => {
    if (stopped) return t.stopped_body;
    if (view.phase === 'lost') return t.reconnecting;
    if (!video) return t.opening_camera;
    if (picture === 'failed') return t.preview_failed;
    return view.since === null ? t.preview_off : null;
  });

  const ev = (v: number) => `${v > 0 ? '+' : ''}${v.toFixed(1)} EV`;
  const change = (part: Partial<backend.Settings>) => backend.changeSettings({ ...view.settings, ...part });
</script>

<main>
  <h1 class="hidden">{t.controls}</h1>
  <div class="frame">
    <div role="img" aria-label={t.video}>
      <canvas
        {@attach play}
        class={{
          mirror: view.settings.mirror,
          turned: view.settings.upside_down,
          blank: picture !== 'playing' || !video,
        }}
      ></canvas>
    </div>
    {#if note}<p class="note" role="status">{note}</p>
    {:else if link?.internet}<p class="note" role="status">{t.tether_internet}</p>{/if}
  </div>
</main>

<section aria-label={t.controls}>
  {#if usable && video && lens}
    {#if names.length > 1}
      <div role="group" aria-labelledby="lens">
        <div id="lens" class="soft">{t.lens}</div>
        <div class="choices">
          {#each names as l (l.id)}
            <button aria-pressed={l.id === video.lens} onclick={() => backend.setLens(l.id)}>{l.name}</button>
          {/each}
        </div>
      </div>
    {/if}
    {#if lens.zoom_max > lens.zoom_min}
      <!-- 배율은 곱으로 느껴지므로 로그 눈금을 씀. -->
      <Slider
        id="zoom"
        label={t.zoom}
        value={Math.log2(video.zoom)}
        min={Math.log2(lens.zoom_min)}
        max={Math.log2(lens.zoom_max)}
        step={0.01}
        text={(v) => t.zoom_value(2 ** v)}
        onmove={(v) => backend.adjust({ zoom: Math.min(Math.max(2 ** v, lens.zoom_min), lens.zoom_max) })}
      />
    {/if}
    {#if lens.ev_max > lens.ev_min}
      <Slider
        id="ev"
        label={t.exposure}
        value={video.ev}
        min={lens.ev_min}
        max={lens.ev_max}
        step={0.1}
        text={ev}
        onmove={(v) => backend.adjust({ ev: v })}
      />
    {/if}
    <div class="row toggles">
      <button aria-pressed={view.settings.mirror} onclick={() => change({ mirror: !view.settings.mirror })}>{t.mirror}</button>
      <button aria-pressed={view.settings.upside_down} onclick={() => change({ upside_down: !view.settings.upside_down })}>{t.rotate}</button>
      {#if lens.focus_lock}
        <button aria-pressed={video.focus_lock} onclick={() => backend.adjust({ focus_lock: !video.focus_lock })}>{t.focus_lock}</button>
      {/if}
      {#if lens.wb_lock}
        <button aria-pressed={video.wb_lock} onclick={() => backend.adjust({ wb_lock: !video.wb_lock })}>{t.wb_lock}</button>
      {/if}
      {#if lens.torch}
        <button aria-pressed={video.torch} onclick={() => backend.adjust({ torch: !video.torch })}>{t.torch}</button>
      {/if}
    </div>
  {/if}
  <div class="main">
    {#if stopped}
      <button class="primary" onclick={backend.retry}>{t.restart}</button>
    {:else if installable}
      <button class="primary" onclick={oncamera}>{t.camera_install}</button>
    {:else if view.camera === 'ready'}
      <button class="primary" onclick={() => backend.switchOutput(!view.on)}>{view.on ? t.stop : t.start}</button>
    {/if}
  </div>
</section>

<style>
  main {
    flex: 1;
    display: grid;
    place-items: center;
    min-height: 0;
    margin: 20px 24px;
    container-type: size;
  }
  .frame {
    position: relative;
    width: min(100cqw, 100cqh * 16 / 9);
    aspect-ratio: 16 / 9;
    border-radius: 6px;
    background: #161616;
    overflow: hidden;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .mirror {
    transform: scaleX(-1);
  }
  .turned {
    transform: rotate(180deg);
  }
  .mirror.turned {
    transform: scaleY(-1);
  }
  .blank {
    visibility: hidden;
  }
  .note {
    position: absolute;
    left: 16px;
    bottom: 16px;
    max-width: calc(100% - 32px);
    padding: 8px 14px;
    border: 1px solid #5a5a57;
    border-radius: 4px;
    background: #161616;
    color: #ffffff;
  }
  section {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px 20px;
    min-height: 98px;
    padding: 14px 24px 18px;
    border-top: 1px solid var(--line);
    background: var(--face);
  }
  #lens {
    margin-bottom: 4px;
  }
  .toggles {
    gap: 8px;
  }
  .main {
    margin-left: auto;
  }
  .main button {
    min-width: 136px;
  }
</style>
