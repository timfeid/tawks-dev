<script lang="ts">
  import { Info } from '@lucide/svelte';
  import * as Popover from '@tawks/ui/popover/index.js';
  import type { WorkflowDisplay as Display } from '@tawks/workflow-types';
  import * as look from '../../look';
  import type { Props } from '../workflow-display.svelte';
  import WorkflowDisplay from '../workflow-display.svelte';

  let { content, about, inputs, workflow, ...rest }: Omit<Props, 'display'> & { content: Display[]; about: string } =
    $props();

  let open = $state(false);
  // Opened by a press, it stays until pressed again or dismissed; opened by
  // the pointer or by focus resting on it, it leaves when they do.
  let pinned = $state(false);
  let leaving: ReturnType<typeof setTimeout> | undefined;
  const LEAVE_MS = 180;

  function stay() {
    clearTimeout(leaving);
  }

  function show() {
    stay();
    open = true;
  }

  function leave() {
    if (pinned) return;
    stay();
    leaving = setTimeout(() => (open = false), LEAVE_MS);
  }

  function press() {
    stay();
    if (open && !pinned) pinned = true;
    else {
      open = !open;
      pinned = open;
    }
  }

  const byMouse = (event: PointerEvent) => event.pointerType === 'mouse';
</script>

<Popover.Root
  bind:open
  onOpenChange={(next) => {
    if (!next) pinned = false;
  }}
>
  <Popover.Trigger>
    {#snippet child({ props })}
      {@const { onclick: _toggle, ...trigger } = props}
      <button
        {...trigger}
        type="button"
        class={look.sectionInfo.button}
        aria-label="About {about}"
        onclick={press}
        onpointerenter={(event) => byMouse(event) && show()}
        onpointerleave={(event) => byMouse(event) && leave()}
        onfocus={(event) => event.currentTarget.matches(':focus-visible') && show()}
        onblur={leave}
      >
        <Info class={look.sectionInfo.icon} />
      </button>
    {/snippet}
  </Popover.Trigger>
  <Popover.Content
    class={look.sectionInfo.panel}
    align="start"
    sideOffset={8}
    collisionPadding={16}
    trapFocus={false}
    onOpenAutoFocus={(event) => event.preventDefault()}
    onCloseAutoFocus={(event) => event.preventDefault()}
    onpointerenter={(event) => byMouse(event) && stay()}
    onpointerleave={(event) => byMouse(event) && leave()}
  >
    {#each content as child}
      <WorkflowDisplay {...rest} {inputs} {workflow} display={child} />
    {/each}
  </Popover.Content>
</Popover.Root>
