<script lang="ts">
  import { t } from './lib/text';

  let { kind }: { kind: 'allow' | 'debugging' | 'app' } = $props();
  const label = $derived({ allow: t.allow_art, debugging: t.debugging_art, app: null }[kind]);
</script>

<div class="phone" role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : 'true'}>
  {#if kind === 'allow'}
    <div class="screen wall">
      <div class="prompt">
        <div class="head">{t.dialog_title}</div>
        <div class="grey">{t.dialog_body}</div>
        <div class="check">
          <svg width="22" height="22" viewBox="0 0 22 22">
            <rect x="1" y="1" width="20" height="20" rx="4" fill="#161616" />
            <path d="M6 11.5l3.4 3.4L16 8" fill="none" stroke="#fff" stroke-width="2.2" />
          </svg>
          {t.dialog_always}
        </div>
        <div class="answers"><span class="grey">{t.cancel}</span><span class="pill">{t.dialog_allow}</span></div>
      </div>
    </div>
  {:else if kind === 'debugging'}
    <div class="screen list">
      <div class="head">{t.developer_options}</div>
      <div class="item faint"><span>{t.stay_awake}</span><i class="toggle"></i></div>
      <div class="item marked">
        <span>{t.usb_debugging}<small class="grey">{t.usb_debugging_help}</small></span><i class="toggle on"></i>
      </div>
      <div class="item faint"><span class="bar"></span><i class="toggle"></i></div>
      <div class="item faint"><span class="bar short"></span><i class="toggle"></i></div>
    </div>
  {:else}
    <div class="screen wall">
      <div class="app">
        <svg width="72" height="72" viewBox="0 0 72 72">
          <rect width="72" height="72" rx="18" fill="#161616" />
          <g transform="translate(16 15) scale(1.68)" fill="#fff">
            <path fill-rule="evenodd" d="M8 2h8a1.5 1.5 0 0 1 1.5 1.5v11h-11v-11A1.5 1.5 0 0 1 8 2zM12 6.2a2.3 2.3 0 1 0 0 4.6a2.3 2.3 0 1 0 0-4.6z" />
            <path d="M4 16h16v2.4h-6.8V20H17v2H7v-2h3.8v-1.6H4z" />
          </g>
        </svg>
        Clampcam
      </div>
    </div>
  {/if}
</div>

<style>
  /* 폰 화면의 예시라서 앱의 밝고 어두운 테마를 따르지 않음. */
  .phone {
    width: 280px;
    height: 540px;
    padding: 9px;
    border: 1px solid var(--line);
    border-radius: 38px;
    background: #1e1e1d;
    color: #161616;
  }
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: 14px;
    border-radius: 29px;
    background: #ffffff;
    overflow: hidden;
  }
  .wall {
    align-items: center;
    justify-content: center;
    background: #4f6c74;
  }
  .head {
    font-size: 17px;
    font-weight: 600;
    word-break: keep-all;
  }
  .grey {
    color: #5c5c5a;
  }
  .prompt {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
    padding: 20px 18px 12px;
    border-radius: 22px;
    background: #ffffff;
    font-size: 14px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .check svg {
    flex: none;
  }
  .answers {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 20px;
  }
  .pill {
    padding: 6px 18px;
    border: 3px solid #161616;
    border-radius: 22px;
    font-weight: 600;
  }
  .list {
    gap: 6px;
    padding: 36px 10px 0;
    font-size: 14px;
  }
  .list .head {
    padding: 0 10px 10px;
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 62px;
    padding: 8px 10px;
    border-radius: 10px;
  }
  .item small {
    display: block;
    font-size: 12px;
    line-height: 1.35;
  }
  .marked {
    border: 3px solid #161616;
    font-weight: 600;
  }
  .marked small {
    font-weight: 400;
  }
  .faint {
    color: #5c5c5a;
  }
  .bar {
    width: 118px;
    height: 10px;
    border-radius: 5px;
    background: #dadad6;
  }
  .short {
    width: 84px;
  }
  .toggle {
    position: relative;
    flex: none;
    width: 40px;
    height: 24px;
    border-radius: 12px;
    background: #bdbdb9;
  }
  .toggle::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #ffffff;
  }
  .toggle.on {
    background: #161616;
  }
  .toggle.on::after {
    left: 19px;
  }
  .app {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: #ffffff;
    font-weight: 600;
  }
</style>
