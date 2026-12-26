<script lang="ts">
  type Props = {
    id: string;
    label: string;
    value: number;
    min: number;
    max: number;
    step: number;
    text: (value: number) => string;
    /** 값을 다 보내면 끝남. */
    onmove: (value: number) => Promise<void>;
  };
  let { id, label, value, min, max, step, text, onmove }: Props = $props();

  /** 끄는 동안에는 늦게 도착한 값에 손잡이가 끌려가지 않게 함. */
  let held = $state<number | null>(null);
  const shown = $derived(held ?? value);

  function move(event: Event & { currentTarget: HTMLInputElement }) {
    held = event.currentTarget.valueAsNumber;
    void onmove(held);
  }
  async function drop(event: Event & { currentTarget: HTMLInputElement }) {
    const last = event.currentTarget.valueAsNumber;
    await onmove(last);
    if (held === last) held = null;
  }
</script>

<div>
  <label for={id}>{label}<output for={id}>{text(shown)}</output></label>
  <input {id} type="range" {min} {max} {step} value={shown} aria-valuetext={text(shown)} oninput={move} onchange={drop} />
</div>

<style>
  div {
    flex: 1 1 120px;
    max-width: 220px;
  }
  label {
    display: flex;
    justify-content: space-between;
    color: var(--soft);
  }
  output {
    color: var(--ink);
    font-weight: 600;
  }
  input {
    appearance: none;
    display: block;
    width: 100%;
    height: 44px;
    margin: 0;
    background: none;
    cursor: pointer;
  }
  input::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: var(--track);
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 14px;
    height: 26px;
    margin-top: -11px;
    border-radius: 3px;
    background: var(--ink);
  }
  @media (forced-colors: active) {
    input {
      appearance: auto;
    }
  }
</style>
