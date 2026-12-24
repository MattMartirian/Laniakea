<script lang="ts">
  /**
   * A thin slider in the look of the player's timeline: the part up to the knob in the accent colour, the rest
   * dim, a round knob that grows a little under the pointer. `centered` fills from the middle instead of the left,
   * for values that go both ways (a gain in dB). It is a real range input, so the keyboard and screen readers work.
   */
  let {
    value,
    min,
    max,
    step = 1,
    label,
    centered = false,
    oninput,
  }: {
    value: number;
    min: number;
    max: number;
    step?: number;
    label: string;
    centered?: boolean;
    oninput: (value: number) => void;
  } = $props();

  const share = $derived(max > min ? (Math.min(max, Math.max(min, value)) - min) / (max - min) : 0);
  const from = $derived(centered ? Math.min(share, 0.5) : 0);
  const to = $derived(centered ? Math.max(share, 0.5) : share);
</script>

<input
  class="slider"
  type="range"
  {min}
  {max}
  {step}
  {value}
  aria-label={label}
  style:--from="{from * 100}%"
  style:--to="{to * 100}%"
  oninput={(e) => oninput(e.currentTarget.valueAsNumber)}
/>

<style>
  .slider {
    appearance: none;
    width: 100%;
    height: 20px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }
  .slider::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(
      to right,
      var(--slider-rest, rgb(255 255 255 / 0.18)) var(--from),
      var(--accent) var(--from) var(--to),
      var(--slider-rest, rgb(255 255 255 / 0.18)) var(--to)
    );
  }
  .slider::-webkit-slider-thumb {
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -5px;
    border: 0;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 35%, transparent);
    transition: transform var(--m-micro) ease-out, box-shadow var(--m-micro) ease-out;
  }
  .slider:hover::-webkit-slider-thumb {
    transform: scale(1.15);
  }
  .slider:active::-webkit-slider-thumb {
    box-shadow: 0 0 0 5px color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .slider:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 4px;
  }
</style>
