<script lang="ts">
  import { t } from './lib/text';
</script>

<div class="window" role="img" aria-label={t.camera_art}>
  <div class="top"><i></i><i></i><i></i></div>
  <div class="body">
    <div class="name">{t.camera_list}</div>
    <div class="field">Clampcam<svg width="12" height="12" viewBox="0 0 12 12"><path d="M2 8l4-4 4 4" fill="none" stroke="currentColor" stroke-width="1.8" /></svg></div>
    <div class="menu">
      <div class="item faint">{t.camera_other}</div>
      <div class="item picked">
        Clampcam<svg width="16" height="16" viewBox="0 0 16 16"><path d="M3 8.5l3.2 3.2L13 5" fill="none" stroke="currentColor" stroke-width="2.2" /></svg>
      </div>
    </div>
  </div>
</div>

<style>
  .window {
    width: 340px;
    max-width: 100%;
    border: 1px solid var(--edge);
    border-radius: 8px;
    background: var(--face);
    overflow: hidden;
  }
  .top {
    display: flex;
    justify-content: flex-end;
    gap: 14px;
    padding: 13px 16px;
    border-bottom: 1px solid var(--line);
  }
  .top i {
    width: 9px;
    height: 9px;
    border: 1.5px solid var(--edge);
    border-radius: 1px;
  }
  .body {
    padding: 22px 24px 40px;
  }
  .name {
    margin-bottom: 6px;
    color: var(--soft);
  }
  .field,
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 44px;
    padding: 0 14px;
  }
  .field {
    border: 1px solid var(--edge);
    border-radius: 6px;
  }
  .menu {
    margin-top: 4px;
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
  }
  .faint {
    color: var(--soft);
  }
  .picked {
    background: var(--ink);
    color: var(--face);
    font-weight: 600;
  }
</style>
