<script lang="ts" module>
  let lastId = 0;
</script>

<script lang="ts">
  import { getContext } from 'svelte';
  import { DatePicker } from '@tawks/ui/date-picker/index.js';
  import { Label } from '@tawks/ui/label/index.js';
  import { onChange } from '../workflow';
  import { interpolate } from '../../utils.js';
  import * as look from '../../look';
  import type { Props } from '../workflow-input.svelte';
  import type { WorkflowStateProvider } from '../../workflow';
  import { resolveDay } from './day';

  let { workflow, input, inputs, changed, value, readonly }: Props = $props();
  const provider = getContext<WorkflowStateProvider>('workflow-provider');

  let date = $derived.by(() => {
    if (typeof input.input.type === 'string' || !('Date' in input.input.type)) return;
    return input.input.type.Date;
  });

  let day = $derived(resolveDay(value) ?? '');
  let min = $derived(date?.min ? resolveDay(interpolate(inputs, date.min)) : null);
  let max = $derived(date?.max ? resolveDay(interpolate(inputs, date.max)) : null);
  let label = $derived(date?.label ? interpolate(inputs, date.label) : '');
  const triggerId = `workflow-date-${++lastId}`;

  function picked(next: string) {
    changed?.(next);
    if (!input.input.on_change_action) return;
    onChange(provider, workflow.instance_id, inputs, { [input.id]: next }, input.input.on_change_action as any);
  }
</script>

{#if date}
  <div class={look.field}>
    {#if label}<Label for={triggerId}>{label}</Label>{/if}
    <!-- The form reads values from the DOM, and a default nobody touched has to reach it too. -->
    <input type="hidden" data-input-clears value={day} oninput={() => changed?.('')} />
    <DatePicker
      id={triggerId}
      value={day}
      {min}
      {max}
      placeholder={date.placeholder ?? 'Pick a day'}
      disabled={readonly}
      clearable={!input.input.required}
      aria-required={input.input.required}
      aria-label={label ? undefined : (date.placeholder ?? input.id)}
      onValueChange={picked}
    />
  </div>
{/if}
