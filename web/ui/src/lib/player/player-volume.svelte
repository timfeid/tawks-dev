<script lang="ts">
  import { Volume1, Volume2, VolumeX } from '@lucide/svelte';
  import { Button } from '../button/index.js';
  import { Slider } from '../slider/index.js';

  let {
    value,
    max = 100,
    step = 1,
    label,
    title,
    muteLabel,
    unmuteLabel,
    onchange,
    onmute,
  }: {
    value: number;
    max?: number;
    step?: number;
    /** What is being turned up, for screen readers: "TV volume". */
    label: string;
    title?: string;
    muteLabel?: string;
    unmuteLabel?: string;
    onchange: (value: number) => void;
    onmute: () => void;
  } = $props();
</script>

<Button
  variant="ghost"
  size="icon"
  onclick={onmute}
  aria-label={value === 0 ? (unmuteLabel ?? `Unmute, ${label}`) : (muteLabel ?? `Mute, ${label}`)}
  title={value === 0 ? 'Unmute' : 'Mute'}
>
  {#if value === 0}<VolumeX />{:else if value < max / 2}<Volume1 />{:else}<Volume2 />{/if}
</Button>
<div class="mr-2 w-24" title={title ?? `${label}: ${Math.round((value / max) * 100)}%`}>
  <Slider
    type="single"
    {value}
    onValueChange={onchange}
    min={0}
    {max}
    {step}
    aria-label={label}
    thumbLabel={label}
  />
</div>
