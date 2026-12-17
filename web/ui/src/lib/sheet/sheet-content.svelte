<script lang="ts" module>
  import { tv, type VariantProps } from 'tailwind-variants';
  export const sheetVariants = tv({
    base: 'bg-background data-[state=open]:animate-in data-[state=closed]:animate-out fixed z-50 gap-4 p-6 shadow-lg transition ease-in-out data-[state=closed]:duration-300 data-[state=open]:duration-500',
    variants: {
      side: {
        top: 'data-[state=closed]:slide-out-to-top data-[state=open]:slide-in-from-top inset-x-0 top-0 border-b',
        bottom:
          'data-[state=closed]:slide-out-to-bottom data-[state=open]:slide-in-from-bottom inset-x-0 bottom-[calc(var(--keyboard-inset,0px)-var(--viewport-top,0px))] border-t',
        left: 'data-[state=closed]:slide-out-to-left data-[state=open]:slide-in-from-left inset-y-0 left-0 h-full w-3/4 border-r sm:max-w-sm',
        right:
          'data-[state=closed]:slide-out-to-right data-[state=open]:slide-in-from-right inset-y-0 right-0 h-full w-3/4 border-l sm:max-w-sm',
      },
    },
    defaultVariants: {
      side: 'right',
    },
  });

  export type Side = VariantProps<typeof sheetVariants>['side'];
</script>

<script lang="ts">
  import { Dialog as SheetPrimitive, type WithoutChildrenOrChild } from 'bits-ui';
  import { X } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import SheetOverlay from './sheet-overlay.svelte';
  import { cn } from '../utils.js';

  let {
    ref = $bindable(null),
    class: className,
    side = 'right',
    portalProps,
    modal = true,
    closeClass,
    children,
    ...restProps
  }: WithoutChildrenOrChild<SheetPrimitive.ContentProps> & {
    portalProps?: SheetPrimitive.PortalProps;
    side?: Side;
    /** False leaves what's underneath undimmed and usable while the sheet is open. */
    modal?: boolean;
    /** Lines the close button up with a header that isn't at the sheet's own padding. */
    closeClass?: string;
    children: Snippet;
  } = $props();

  const beside = $derived(
    modal
      ? {}
      : {
          trapFocus: false,
          preventScroll: false,
          interactOutsideBehavior: 'ignore' as const,
          onOpenAutoFocus: (event: Event) => event.preventDefault(),
          onCloseAutoFocus: (event: Event) => event.preventDefault(),
        },
  );
</script>

<SheetPrimitive.Portal {...portalProps}>
  {#if modal}<SheetOverlay />{/if}
  <SheetPrimitive.Content
    bind:ref
    class={cn(sheetVariants({ side }), className)}
    {...beside}
    {...restProps}
  >
    {@render children?.()}
    <SheetPrimitive.Close
      class={cn(
        'ring-offset-background focus:ring-ring data-[state=open]:bg-secondary absolute right-4 top-4 rounded-sm opacity-70 transition-opacity hover:opacity-100 focus:outline-none focus:ring-2 focus:ring-offset-2 disabled:pointer-events-none',
        closeClass,
      )}
    >
      <X class="size-4" />
      <span class="sr-only">Close</span>
    </SheetPrimitive.Close>
  </SheetPrimitive.Content>
</SheetPrimitive.Portal>
