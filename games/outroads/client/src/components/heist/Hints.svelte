<script lang="ts">
  import { ChevronRight, X } from '@lucide/svelte';
  import { heistKeys, keyOf } from '../../lib/controls.svelte';
  import type { Role } from '../../heist/protocol';

  let { role, touch, route, onclose }: { role: Role; touch: boolean; route: boolean; onclose: () => void } = $props();

  const key = (action: string, tap: string) => (touch ? tap : keyOf(heistKeys, action) || 'a key you pick in Controls');
  const steps = $derived(
    role === 'thief'
      ? [
          { title: 'Find the car', text: `The order at the top names the car and two towns. ${route ? 'Follow the cyan line on the map to the nearer one.' : 'Both are ringed on the map. Find your own way there.'}` },
          { title: 'Walk the street', text: `Park, get out with ${key('interact', 'Use')} and walk. Your flashlight (${key('torch', 'the Torch button')}) shows a colour, and a car that fits the order glows green.` },
          { title: 'Take it in', text: `${key('interact', 'Use')} at the car to break in, then drive it to the port gate. Plate readers on the highways report it.` },
          { title: 'Keep it cool', text: 'Being seen raises the heat. Lose a chase and stay out of the red search ring before you head in.' },
        ]
      : [
          { title: 'Your cruiser', text: `Dispatch calls in break-ins and plate reader hits. The newest call shows at the top${route ? ', with a line to it on the map' : ' and on the map'}.` },
          { title: 'Chase', text: `Siren ${key('siren', 'button')}, spotlight ${key('torch', 'button')}. Keep the stolen car in sight or it turns into a search.` },
          { title: 'Stop it', text: `Box it in, or lay spikes (${key('spike', 'button')}) ahead of it. Thieves on foot can be caught by hand.` },
        ],
  );
  let index = $state(0);
  const step = $derived(steps[Math.min(index, steps.length - 1)]);
</script>

<aside class="panel hints" aria-live="polite">
  <header>
    <span>{index + 1} of {steps.length}</span>
    <strong>{step.title}</strong>
    <button class="chip icon" aria-label="Close the tips" onclick={onclose}><X size={14} /></button>
  </header>
  <p>{step.text}</p>
  <footer>
    <button class="ghost tiny" onclick={onclose}>Skip</button>
    {#if index < steps.length - 1}
      <button class="primary tiny" onclick={() => index++}>Next <ChevronRight size={14} /></button>
    {:else}
      <button class="primary tiny" onclick={onclose}>Got it</button>
    {/if}
  </footer>
</aside>

<style>
  .hints {
    position: absolute;
    left: 16px;
    top: 30%;
    width: min(300px, calc(100% - 32px));
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 9;
    border-left: 4px solid var(--signal);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  header span {
    font-size: 11px;
    color: var(--text-faint);
  }
  header strong {
    font-family: var(--font-sign);
    font-size: 17px;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  header button {
    margin-left: auto;
    width: 26px;
    height: 26px;
  }
  p {
    margin: 0;
    font-size: 14px;
    line-height: 1.4;
    color: var(--text-dim);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  .tiny {
    height: 28px;
    font-size: 12px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  @media (max-width: 640px) {
    .hints {
      left: 12px;
      top: 40%;
      width: min(250px, calc(100% - 150px));
    }
  }
</style>
