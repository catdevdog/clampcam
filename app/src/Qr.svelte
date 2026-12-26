<script lang="ts">
  import type { QrCode } from './lib/backend';

  let { code, label, size = 224 }: { code: QrCode | null; label: string; size?: number } = $props();
</script>

<!-- 어두운 테마에서도 흰 바탕이어야 폰이 읽을 수 있음. -->
<div class="qr" style:width="{size}px">
  {#if code}
    <svg role="img" aria-label={label} viewBox="-4 -4 {code.size + 8} {code.size + 8}" shape-rendering="crispEdges">
      <path d={code.path} fill="#161616" />
    </svg>
  {/if}
</div>

<style>
  .qr {
    max-width: min(100%, 32vh);
    aspect-ratio: 1;
    border-radius: 4px;
    background: #ffffff;
  }
  svg {
    display: block;
    width: 100%;
  }
</style>
