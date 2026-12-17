<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '../utils.js';

  let {
    idle = false,
    label,
    class: className,
    start,
    children,
  }: {
    /** Hides the bar while the pointer rests over a full screen picture. */
    idle?: boolean;
    label: string;
    class?: string;
    start?: Snippet;
    children?: Snippet;
  } = $props();
</script>

<!-- The player's controls along the bottom of its picture. It shows while the picture is hovered and stays on for touch. -->
<div class={cn('player-bar', className)} class:idle role="group" aria-label={label}>
  {@render start?.()}
  <div class="ml-auto flex items-center gap-1">
    {@render children?.()}
  </div>
</div>

<style>
  .player-bar {
    position: absolute;
    inset-inline: 0;
    bottom: 0;
    z-index: 20;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
    padding: 0.375rem;
    background: rgb(0 0 0 / 0.7);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.12s;
  }
  :global(:hover) > .player-bar,
  .player-bar:focus-within,
  .player-bar:has(:global([data-state='open'])) {
    opacity: 1;
    pointer-events: auto;
  }
  /* A blur over moving video is redrawn on every frame, even while the bar is invisible,
     and phones cannot afford it: it is only on while the bar shows, and never on touch. */
  @media (hover: hover) {
    :global(:hover) > .player-bar,
    .player-bar:focus-within,
    .player-bar:has(:global([data-state='open'])) {
      backdrop-filter: blur(12px);
    }
  }
  @media (hover: none) {
    .player-bar {
      opacity: 1;
      pointer-events: auto;
      background: rgb(0 0 0 / 0.8);
    }
  }
  .player-bar.idle:not(:has(:global([data-state='open']))) {
    backdrop-filter: none;
    opacity: 0;
    pointer-events: none;
    transition-duration: 0.2s;
  }
</style>
