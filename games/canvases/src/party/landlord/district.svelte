<script lang="ts">
  import { Hammer, Shuffle } from '@lucide/svelte';
  import { GROUP_INFO, card, cardTitle, inkOn, type LandlordSet } from './rules';

  /**
   * One district on a player's table: its colour, how many deeds of the full
   * set are held, the rent it earns now and the deeds themselves. `pickDeed`
   * turns the deeds it allows into buttons; `pickSet` the whole tile.
   */
  let {
    set,
    names = true,
    pickDeed = null,
    pickSet = null,
    pickable = null,
    chosen = [],
    moveDeed = null,
    movable = [],
    whyNot = null,
  }: {
    set: LandlordSet;
    /** Lists the deeds by name; off for the one-line form. */
    names?: boolean;
    pickDeed?: ((id: number) => void) | null;
    pickSet?: (() => void) | null;
    /** The deeds `pickDeed` may take; all of them when left out. */
    pickable?: number[] | null;
    chosen?: number[];
    /** Opens the choice of where else one of the `movable` deeds could sit. */
    moveDeed?: ((id: number) => void) | null;
    movable?: number[];
    /** Why nothing here can be picked, while something else is being picked. */
    whyNot?: string | null;
  } = $props();

  const info = $derived(GROUP_INFO[set.group]);
  const fullRent = $derived(info.rents[info.rents.length - 1]);
  const canPick = (id: number) => !!pickDeed && (!pickable || pickable.includes(id));
</script>

{#snippet body()}
  <span class="head" style:background={info.color} style:color={inkOn(info.color)}>
    <span class="name">{info.title}</span>
    <span class="pips" aria-label="{set.cards.length} of {info.size} deeds">
      {#each Array(info.size) as _, n (n)}<i class:on={n < set.cards.length}></i>{/each}
    </span>
  </span>
  <span class="rent">
    <b>Rent ${set.rent}</b>
    {#if set.complete}
      <span class="full-tag">Full</span>
    {:else}
      <span class="later" title="Rent once every deed is held">${fullRent} full</span>
    {/if}
    {#if set.renovated}<span class="built" title="Renovation: +$2 rent"><Hammer /></span>{/if}
  </span>
{/snippet}

<div
  class="district"
  class:full={set.complete}
  class:dim={!!whyNot}
  class:target={!!pickSet}
  title={whyNot ?? undefined}
>
  {#if pickSet}
    <button class="whole" onclick={pickSet} aria-label="Take {info.title}">
      {@render body()}
    </button>
  {:else}
    {@render body()}
  {/if}
  {#if names || pickDeed || movable.length}
    <span class="deeds">
      {#each set.cards as id (id)}
        {@const spec = card(id)}
        {#if canPick(id)}
          <button class="deed pick" class:chosen={chosen.includes(id)} onclick={() => pickDeed?.(id)}>
            <span class="street">{cardTitle(spec)}</span><span class="worth">${spec.value}</span>
          </button>
        {:else if moveDeed && movable.includes(id)}
          <button class="deed move" title="{spec.title}. Move it to another district" onclick={() => moveDeed(id)}>
            <span class="street">{cardTitle(spec)}</span><Shuffle />
          </button>
        {:else if names || pickDeed}
          <span class="deed" title={spec.title}><span class="street">{cardTitle(spec)}</span></span>
        {/if}
      {/each}
    </span>
  {/if}
</div>

<style>
  .district {
    display: flex;
    flex-direction: column;
    min-width: 0;
    border-radius: 0.5em;
    overflow: hidden;
    background: rgba(15, 23, 42, 0.72);
    box-shadow: inset 0 0 0 0.07em rgba(255, 255, 255, 0.14);
  }
  .district.full {
    box-shadow:
      inset 0 0 0 0.12em #fbbf24,
      0 0 0.7em rgba(251, 191, 36, 0.35);
  }
  .district.dim {
    opacity: 0.4;
  }
  .district.target {
    box-shadow:
      inset 0 0 0 0.14em #fde047,
      0 0 0.8em rgba(253, 224, 71, 0.6);
  }
  .whole {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .whole:hover,
  .whole:focus-visible {
    filter: brightness(1.2);
    outline: none;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4em;
    padding: 0.2em 0.45em;
    font-weight: 800;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pips {
    display: inline-flex;
    flex: none;
    gap: 0.18em;
  }
  .pips i {
    width: 0.62em;
    height: 0.62em;
    border-radius: 999px;
    box-shadow: inset 0 0 0 0.1em currentColor;
    opacity: 0.5;
  }
  .pips i.on {
    background: currentColor;
    opacity: 1;
  }
  .rent {
    display: flex;
    align-items: center;
    gap: 0.4em;
    padding: 0.18em 0.45em;
    font-size: 0.9em;
    white-space: nowrap;
  }
  .rent b {
    font-weight: 800;
    color: #bbf7d0;
  }
  .later {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: rgba(255, 255, 255, 0.55);
  }
  .full-tag {
    padding: 0 0.4em;
    border-radius: 999px;
    background: #fbbf24;
    color: #1c1917;
    font-size: 0.85em;
    font-weight: 900;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .built {
    display: inline-flex;
    color: #fde68a;
  }
  .built :global(svg),
  .deed :global(svg) {
    width: 0.95em;
    height: 0.95em;
    flex: none;
  }
  .deeds {
    display: flex;
    flex-direction: column;
    gap: 0.12em;
    padding: 0 0.3em 0.3em;
  }
  .deed {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.3em;
    min-width: 0;
    padding: 0.08em 0.3em;
    border: 0;
    border-radius: 0.3em;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.85);
    font: inherit;
    font-size: 0.86em;
    text-align: left;
  }
  .street {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .worth {
    flex: none;
    font-weight: 800;
    color: #bbf7d0;
  }
  .deed.pick {
    padding: 0.3em 0.4em;
    background: rgba(253, 224, 71, 0.16);
    box-shadow: inset 0 0 0 0.09em #fde047;
    color: #fff;
    cursor: pointer;
  }
  .deed.pick:hover,
  .deed.pick:focus-visible {
    background: rgba(253, 224, 71, 0.34);
    outline: none;
  }
  .deed.move {
    box-shadow: inset 0 0 0 0.07em rgba(255, 255, 255, 0.35);
    cursor: pointer;
  }
  .deed.move:hover,
  .deed.move:focus-visible {
    background: rgba(255, 255, 255, 0.2);
    outline: none;
  }
  .deed.pick.chosen {
    background: #fde047;
    color: #1c1917;
  }
  .deed.pick.chosen .worth {
    color: #14532d;
  }
</style>
