<script lang="ts">
  import type { Snippet } from 'svelte';
  import CopyLog from './CopyLog.svelte';
  import { t } from './lib/text';

  type Props = {
    title: string;
    body: string;
    detail?: string | null;
    /** 자동으로 넘어가는 단계. `now`번째를 진행 중. */
    steps?: string[];
    now?: number;
    /** 사용자가 차례대로 할 일. */
    todo?: string[];
    actions?: Snippet;
    art?: Snippet;
    error?: string | null;
  };
  let { title, body, detail, steps, now = 0, todo, actions, art, error }: Props = $props();
</script>

<main>
  <div class="text">
    <h1>{title}</h1>
    <p class="body soft">{body}</p>
    {#if detail}<p class="detail">{detail}</p>{/if}
    {#if steps}
      <ol aria-label={t.steps} class="steps">
        {#each steps as step, i (i)}
          <li class={{ now: i === now, later: i > now }}>
            <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24" fill="none">
              {#if i < now}
                <circle cx="12" cy="12" r="11" fill="var(--ink)" />
                <path d="M7 12.5l3.4 3.4L17 9" stroke="var(--bg)" stroke-width="2.2" />
              {:else if i === now}
                <circle cx="12" cy="12" r="10" stroke="var(--ink)" stroke-width="2.4" />
                <circle cx="12" cy="12" r="4.5" fill="var(--ink)" />
              {:else}
                <circle cx="12" cy="12" r="10" stroke="var(--edge)" stroke-width="2" />
              {/if}
            </svg>
            <span>{step}<span class="hidden">, {i < now ? t.step_done : i === now ? t.step_now : t.step_later}</span></span>
          </li>
        {/each}
      </ol>
    {/if}
    {#if todo}
      <ol class="todo">
        {#each todo as step, i (i)}<li>{step}</li>{/each}
      </ol>
    {/if}
    {#if actions}<div class="row actions">{@render actions()}</div>{/if}
    <p role="alert" class="error">{error ?? ''}</p>
    <CopyLog />
  </div>
  {#if art}<div class="art">{@render art()}</div>{/if}
</main>

<style>
  main {
    flex: 1;
    display: flex;
    min-height: 0;
    overflow: auto;
  }
  .text {
    flex: 1 1 520px;
    display: flex;
    flex-direction: column;
    justify-content: safe center;
    gap: 12px;
    padding: 40px 56px;
  }
  h1,
  .body {
    max-width: 540px;
  }
  .body {
    font-size: 16px;
  }
  .detail {
    max-width: 540px;
    padding: 10px 14px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--face);
  }
  ol {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 540px;
    margin: 16px 0;
    padding: 0;
    font-size: 16px;
  }
  .steps {
    list-style: none;
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .steps svg {
    flex: none;
  }
  .now {
    font-weight: 600;
  }
  .later {
    color: var(--soft);
  }
  .todo {
    padding-left: 24px;
  }
  .todo li {
    padding-left: 6px;
    word-break: keep-all;
  }
  .actions {
    margin-top: 12px;
  }
  .error:empty {
    display: none;
  }
  .error {
    max-width: 540px;
    font-weight: 600;
  }
  .art {
    flex: 1 1 380px;
    display: flex;
    align-items: safe center;
    justify-content: center;
    padding: 32px;
    background: var(--art);
    overflow: hidden;
  }
  @media (max-width: 860px) {
    .art {
      display: none;
    }
  }
</style>
