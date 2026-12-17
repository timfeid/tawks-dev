<script lang="ts">
  import { Calendar as CalendarPrimitive, type WithoutChildrenOrChild } from 'bits-ui';
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { buttonVariants } from '../button/index.js';
  import { cn } from '../utils.js';

  let {
    ref = $bindable(null),
    value = $bindable(),
    placeholder = $bindable(),
    class: className,
    weekdayFormat = 'short',
    years,
    ...restProps
  }: WithoutChildrenOrChild<CalendarPrimitive.RootProps> & {
    /** The years the year list offers. Bits offers the last hundred when unset. */
    years?: number[];
  } = $props();

  const step = cn(buttonVariants({ variant: 'ghost', size: 'icon' }), 'shrink-0');
  const pick =
    'border-input bg-background ring-offset-background focus-visible:ring-ring h-8 min-w-0 cursor-pointer rounded-md border px-2 text-base font-medium focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:outline-none md:text-sm';
</script>

<CalendarPrimitive.Root
  bind:ref
  bind:value={value as never}
  bind:placeholder
  {weekdayFormat}
  class={cn('w-fit max-w-full', className)}
  {...restProps}
>
  {#snippet children({ months, weekdays })}
    <CalendarPrimitive.Header class="flex items-center justify-between gap-1">
      <CalendarPrimitive.PrevButton class={step}><ChevronLeft /></CalendarPrimitive.PrevButton>
      <div class="flex min-w-0 items-center gap-1">
        <CalendarPrimitive.MonthSelect class={pick} monthFormat="short" aria-label="Month" />
        <CalendarPrimitive.YearSelect class={pick} {years} aria-label="Year" />
      </div>
      <CalendarPrimitive.NextButton class={step}><ChevronRight /></CalendarPrimitive.NextButton>
    </CalendarPrimitive.Header>
    {#each months as month (month.value.toString())}
      <CalendarPrimitive.Grid class="mt-3 border-collapse">
        <CalendarPrimitive.GridHead>
          <CalendarPrimitive.GridRow class="flex">
            {#each weekdays as weekday (weekday)}
              <CalendarPrimitive.HeadCell
                class="text-muted-foreground w-9 pb-1 text-center text-xs font-normal pointer-coarse:w-10"
              >
                {weekday.slice(0, 2)}
              </CalendarPrimitive.HeadCell>
            {/each}
          </CalendarPrimitive.GridRow>
        </CalendarPrimitive.GridHead>
        <CalendarPrimitive.GridBody>
          {#each month.weeks as week (week[0].toString())}
            <CalendarPrimitive.GridRow class="flex">
              {#each week as date (date.toString())}
                <CalendarPrimitive.Cell {date} month={month.value} class="p-0 text-center">
                  <CalendarPrimitive.Day
                    class="ring-offset-background hover:bg-accent hover:text-accent-foreground focus-visible:ring-ring data-[selected]:bg-primary data-[selected]:text-primary-foreground data-[today]:border-primary/60 data-[outside-month]:text-muted-foreground inline-flex size-9 cursor-pointer items-center justify-center rounded-md border border-transparent text-sm tabular-nums transition-colors focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:outline-none data-[disabled]:pointer-events-none data-[disabled]:opacity-35 data-[outside-month]:opacity-50 data-[selected]:opacity-100 data-[unavailable]:line-through pointer-coarse:size-10"
                  />
                </CalendarPrimitive.Cell>
              {/each}
            </CalendarPrimitive.GridRow>
          {/each}
        </CalendarPrimitive.GridBody>
      </CalendarPrimitive.Grid>
    {/each}
  {/snippet}
</CalendarPrimitive.Root>
