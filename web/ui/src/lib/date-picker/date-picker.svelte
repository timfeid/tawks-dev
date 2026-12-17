<script lang="ts">
  import { CalendarDate, getLocalTimeZone, today, type DateValue } from '@internationalized/date';
  import { CalendarDays } from '@lucide/svelte';
  import { Button } from '../button/index.js';
  import { Calendar } from '../calendar/index.js';
  import * as Popover from '../popover/index.js';
  import { fieldTriggerLook } from '../select/look.js';
  import { cn } from '../utils.js';

  /** A field that opens a month calendar. Days are `YYYY-MM-DD`, and `''` is none. */
  let {
    value = $bindable(''),
    min = null,
    max = null,
    placeholder = 'Pick a day',
    disabled = false,
    clearable = false,
    open = $bindable(false),
    onValueChange,
    class: className,
    ...restProps
  }: {
    value?: string;
    min?: string | null;
    max?: string | null;
    placeholder?: string;
    disabled?: boolean;
    /** Offers a way back to no day at all. */
    clearable?: boolean;
    open?: boolean;
    onValueChange?: (day: string) => void;
    class?: string;
    id?: string;
    'aria-label'?: string;
    'aria-required'?: boolean;
  } = $props();

  function read(day: string | null | undefined): CalendarDate | undefined {
    const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day ?? '');
    if (!parts) return undefined;
    const [year, month, date] = [Number(parts[1]), Number(parts[2]), Number(parts[3])];
    const read = new CalendarDate(year, month, date);
    return read.year === year && read.month === month && read.day === date ? read : undefined;
  }

  const write = (day: DateValue) =>
    `${String(day.year).padStart(4, '0')}-${String(day.month).padStart(2, '0')}-${String(day.day).padStart(2, '0')}`;

  const spoken = new Intl.DateTimeFormat(undefined, {
    timeZone: 'UTC',
    weekday: 'short',
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  });

  let picked = $derived(read(value));
  let earliest = $derived(read(min));
  let latest = $derived(read(max));
  // Read again each time it opens: a page can sit open past midnight.
  let now = $derived.by(() => {
    void open;
    return today(getLocalTimeZone());
  });
  let allowed = $derived(
    (day: DateValue) => (!earliest || day.compare(earliest) >= 0) && (!latest || day.compare(latest) <= 0),
  );

  // The day the calendar opens on: the picked one, else today, else the nearest day allowed.
  let start = $derived(picked ?? (allowed(now) ? now : earliest && now.compare(earliest) < 0 ? earliest : (latest ?? now)));
  let shown = $state<DateValue | undefined>();
  let content = $state<HTMLElement | null>(null);

  function focusDay(event: Event) {
    event.preventDefault();
    (content?.querySelector<HTMLElement>('[data-calendar-day][data-focused]') ?? content)?.focus();
  }

  let years = $derived.by(() => {
    const from = earliest?.year ?? Math.min(now.year - 100, picked?.year ?? now.year);
    const to = latest?.year ?? Math.max(now.year + 10, picked?.year ?? now.year);
    return Array.from({ length: Math.max(1, to - from + 1) }, (_, i) => from + i);
  });

  function choose(day: string) {
    value = day;
    open = false;
    onValueChange?.(day);
  }
</script>

<Popover.Root
  bind:open
  onOpenChange={(next) => {
    if (next) shown = start;
  }}
>
  <Popover.Trigger
    type="button"
    {disabled}
    data-placeholder={picked ? undefined : ''}
    aria-haspopup="dialog"
    class={cn(fieldTriggerLook, className)}
    {...restProps}
  >
    <span class="min-w-0 flex-1 truncate text-left">
      {picked ? spoken.format(new Date(Date.UTC(picked.year, picked.month - 1, picked.day))) : placeholder}
    </span>
    <CalendarDays class="ml-2 size-4 shrink-0 opacity-50" />
  </Popover.Trigger>
  <Popover.Content bind:ref={content} align="start" class="w-auto max-w-[calc(100vw-2rem)] p-3" onOpenAutoFocus={focusDay}>
    <Calendar
      type="single"
      value={picked}
      bind:placeholder={shown}
      minValue={earliest}
      maxValue={latest}
      {years}
      onValueChange={(day) => {
        if (day) choose(write(day));
        else open = false;
      }}
    />
    {#if allowed(now) || (clearable && picked)}
      <div class="mt-3 flex items-center justify-between gap-2 border-t pt-3">
        {#if allowed(now)}
          <Button variant="ghost" size="sm" onclick={() => choose(write(now))}>Today</Button>
        {:else}
          <span></span>
        {/if}
        {#if clearable && picked}
          <Button variant="ghost" size="sm" onclick={() => choose('')}>Clear</Button>
        {/if}
      </div>
    {/if}
  </Popover.Content>
</Popover.Root>
