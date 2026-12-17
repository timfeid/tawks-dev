<script lang="ts">
  import { Select as SelectPrimitive, type WithoutChild } from 'bits-ui';
  import { ChevronDown } from '@lucide/svelte';
  import { cn } from '../utils.js';
  import { fieldTriggerLook } from './look.js';

  let {
    ref = $bindable(null),
    class: className,
    children,
    chevron = false,
    ...restProps
  }: WithoutChild<SelectPrimitive.TriggerProps> & { chevron?: boolean } = $props();
</script>

<SelectPrimitive.Trigger
  bind:ref
  class={cn(fieldTriggerLook, className)}
  {...restProps}
>
  <!-- One line however long the choice is; the full text is in the list. -->
  <span class="min-w-0 flex-1 truncate text-left">{@render children?.()}</span>
  {#if chevron}<ChevronDown class="ml-2 size-4 shrink-0 opacity-50" />{/if}
</SelectPrimitive.Trigger>
