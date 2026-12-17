<script lang="ts">
  import { shown } from '../../member-names.svelte';
  import * as look from '../../look';
  import type { Props } from '../workflow-display.svelte';

  let { display, inputs }: Props = $props();
  let meter = $derived(typeof display.type !== 'string' && 'Meter' in display.type ? display.type.Meter : null);
  let tone = $derived(look.toneOf(meter?.tone, inputs));
  let percent = $derived.by(() => {
    const n = Number(meter ? shown(inputs, meter.percent) : 0);
    return Number.isFinite(n) ? Math.min(100, Math.max(0, n)) : 0;
  });
</script>

{#if meter?.ranked}
  {@const look_ = look.meter.ranked}
  {@const captioned = !!(meter.label || meter.value)}
  <div class="@container min-w-0">
    <div class={captioned ? look_.box : ''}>
      {#if captioned}
        <span class={look_.label}>{meter.label ? shown(inputs, meter.label) : ''}</span>
        <span class={[look_.value, look.toneText(tone)]}>{meter.value ? shown(inputs, meter.value) : ''}</span>
      {/if}
      <div class={captioned ? look_.track : look_.alone}>
        <div class={[look_.fill, look.toneSolid(tone)]} style:width="{percent}%"></div>
        <div class={look_.half}></div>
      </div>
    </div>
  </div>
{:else if meter}
  {@const look_ = look.meter.plain}
  <div class={look_.box}>
    {#if meter.label || meter.value}
      <div class={look_.head}>
        <span class={look_.label}>{meter.label ? shown(inputs, meter.label) : ''}</span>
        {#if meter.value}<span class={look_.value}>{shown(inputs, meter.value)}</span>{/if}
      </div>
    {/if}
    <div class={look_.track}>
      <div class={[look_.fill, look.toneSolid(tone)]} style:width="{percent}%"></div>
    </div>
  </div>
{/if}
