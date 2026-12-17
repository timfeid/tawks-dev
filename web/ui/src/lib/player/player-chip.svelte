<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '../utils.js';

  let {
    tone = 'default',
    href,
    class: className,
    children,
  }: {
    /** `live` marks a running stream, `alert` something everyone should notice, like recording. */
    tone?: 'default' | 'live' | 'alert';
    href?: string;
    class?: string;
    children: Snippet;
  } = $props();

  const classes = $derived(
    cn(
      'flex min-w-0 max-w-full items-center gap-2 rounded-full px-3 py-1.5 text-xs font-medium text-white',
      tone === 'alert' ? 'bg-red-600/90' : 'bg-black/80',
      href && 'pointer-events-auto hover:bg-black',
      className,
    ),
  );
</script>

<!-- A short fact laid over a player's picture, readable over bright and dark frames alike. -->
{#if href}
  <a {href} class={classes}>{@render children()}</a>
{:else}
  <span class={classes}>
    {#if tone === 'live'}<span class="bg-primary size-2 shrink-0 rounded-full"></span>{/if}
    {@render children()}
  </span>
{/if}
