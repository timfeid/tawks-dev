<script lang="ts">
  import { onMount } from 'svelte';

  /**
   * A clock that keeps running between the server's updates. `seconds` is the
   * last value the server sent; `bar` draws a draining bar under the number.
   */
  let {
    seconds,
    total = 0,
    bar = false,
    urgentAt = 10,
  }: { seconds: number; total?: number; bar?: boolean; urgentAt?: number } = $props();

  let now = $state(performance.now());
  let stamp = $state({ left: 0, at: 0 });

  $effect(() => {
    stamp = { left: seconds, at: performance.now() };
  });

  onMount(() => {
    const timer = setInterval(() => (now = performance.now()), 200);
    return () => clearInterval(timer);
  });

  const left = $derived(Math.max(0, stamp.left - Math.max(0, now - stamp.at) / 1000));
  const urgent = $derived(left <= urgentAt);
  const share = $derived(total > 0 ? Math.min(1, left / total) : 0);
</script>

<span class="countdown" class:urgent class:bar role="timer" aria-label="{Math.ceil(left)} seconds left">
  <span class="number">{Math.ceil(left)}s</span>
  {#if bar}
    <span class="track"><span class="fill" style:width="{share * 100}%"></span></span>
  {/if}
</span>

<style>
  .countdown {
    display: inline-flex;
    align-items: center;
    gap: 0.5em;
    font-variant-numeric: tabular-nums;
    font-weight: 800;
    color: rgba(255, 255, 255, 0.8);
  }
  .countdown.bar {
    display: flex;
    width: 100%;
  }
  .number {
    min-width: 2.4em;
    text-align: right;
  }
  .track {
    flex: 1;
    height: 0.45em;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: #fbbf24;
    transition: width 0.2s linear;
  }
  .urgent {
    color: #fca5a5;
  }
  .urgent .fill {
    background: #ef4444;
  }
  .urgent .number {
    animation: tick 1s steps(2) infinite;
  }
  @keyframes tick {
    50% {
      opacity: 0.55;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .urgent .number {
      animation: none;
    }
  }
</style>
