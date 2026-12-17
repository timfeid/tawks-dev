<script lang="ts">
  import {
    ArrowLeftRight,
    Banknote,
    Hammer,
    HandCoins,
    Handshake,
    KeyRound,
    Layers,
    Receipt,
    Scale,
    Swords,
    TrendingUp,
    Truck,
  } from '@lucide/svelte';
  import { GROUP_INFO, card, cardGist, cardText, cardTitle, groupsOf, inkOn, kindLabel, type Group } from './rules';

  /**
   * One Landlord card. Its width comes from `--cw` on an ancestor and every
   * measure inside follows it. `full` prints the whole rules text instead of
   * the short line, for the enlarged copy.
   */
  let { id, full = false }: { id: number; full?: boolean } = $props();

  const spec = $derived(card(id));
  const kind = $derived(spec.kind.kind);
  const groups = $derived<Group[]>(
    spec.kind.kind === 'property'
      ? [spec.kind.group]
      : spec.kind.kind === 'wild'
        ? spec.kind.groups
        : [],
  );
  const anyDistrict = $derived(kind === 'wild' && groups.length === 0);
  const band = $derived.by(() => {
    if (anyDistrict)
      return `linear-gradient(90deg, ${groupsOf(spec)
        .map((g) => GROUP_INFO[g].color)
        .join(', ')})`;
    if (groups.length === 2)
      return `linear-gradient(115deg, ${GROUP_INFO[groups[0]].color} 0 50%, ${GROUP_INFO[groups[1]].color} 50% 100%)`;
    if (groups.length === 1) return GROUP_INFO[groups[0]].color;
    return 'transparent';
  });
  const bandInk = $derived(groups.length === 1 ? inkOn(GROUP_INFO[groups[0]].color) : '#0f172a');
  const info = $derived(spec.kind.kind === 'property' ? GROUP_INFO[spec.kind.group] : null);

  const icons = {
    cash: Banknote,
    property: KeyRound,
    wild: KeyRound,
    rent_day: Receipt,
    rent_notice: TrendingUp,
    takeover: Swords,
    lawyer_up: Scale,
    backroom_deal: Handshake,
    trade_up: ArrowLeftRight,
    repo_man: Truck,
    fundraiser: HandCoins,

    renovation: Hammer,

    payday: Layers,
  } as const;
  const Icon = $derived(icons[kind]);
</script>

<span class="card k-{kind}" class:full class:deed={kind === 'property' || kind === 'wild'}>
  <span class="band" style:background={band} style:color={bandInk}>
    <span class="value">${spec.value}</span>
    {#if info}
      <span class="district">{info.title}</span>
    {:else if kind === 'wild'}
      <span class="district on-split">Deed</span>
    {:else}
      <span class="label">{kindLabel(spec)}</span>
    {/if}
  </span>
  <span class="body">
    {#if kind === 'cash'}
      <span class="cash">${spec.value}</span>
    {:else}
      <span class="title">{cardTitle(spec)}</span>
    {/if}
    {#if info}
      {#if full}<span class="text">Full at {info.size} deeds.</span>{/if}
      <span class="ladder" aria-label="Rent by deeds held">
        {#each info.rents as rent, n (n)}
          <span class="rung" class:top={n === info.rents.length - 1}>
            <span class="pips">
              {#each info.rents as _, p (p)}<i class:on={p <= n}></i>{/each}
            </span>
            <b>${rent}</b>
          </span>
        {/each}
      </span>
    {:else}
      <span class="art"><Icon /></span>
      <span class="text">{full ? cardText(spec) : cardGist(spec)}</span>
    {/if}
  </span>
</span>

<style>
  .card {
    --ground: #f5efe0;
    --ink: #1c1917;
    display: flex;
    flex: none;
    flex-direction: column;
    /* The font size carries the width so `--cw` may be given in em. */
    font-size: calc(var(--cw, 6em) / 7.4);
    width: 7.4em;
    aspect-ratio: 5 / 7;
    line-height: 1.12;
    border-radius: 0.55em;
    overflow: hidden;
    background: var(--ground);
    color: var(--ink);
    text-align: left;
    box-shadow:
      inset 0 0 0 0.09em rgba(0, 0, 0, 0.28),
      0 0.15em 0.4em rgba(0, 0, 0, 0.35);
    user-select: none;
  }
  .k-cash {
    --ground: #14532d;
    --ink: #ecfdf5;
  }
  .k-rent_day,
  .k-rent_notice {
    --ground: #3b1d6e;
    --ink: #f5f3ff;
  }
  .k-lawyer_up {
    --ground: #1e3a8a;
    --ink: #eff6ff;
  }
  .k-takeover,
  .k-backroom_deal,
  .k-trade_up {
    --ground: #7f1d1d;
    --ink: #fef2f2;
  }
  .k-repo_man,
  .k-fundraiser {
    --ground: #78350f;
    --ink: #fffbeb;
  }
  .k-renovation {
    --ground: #134e4a;
    --ink: #f0fdfa;
  }
  .k-payday {
    --ground: #334155;
    --ink: #f8fafc;
  }
  .band {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.3em;
    min-height: 1.75em;
    padding: 0.22em 0.35em;
  }
  .card:not(.deed) .band {
    color: var(--ink) !important;
    background: rgba(0, 0, 0, 0.22) !important;
  }
  .value {
    flex: none;
    min-width: 1.9em;
    padding: 0.1em 0.3em;
    border-radius: 999px;
    background: #fefce8;
    color: #1c1917;
    font-weight: 900;
    font-size: 0.95em;
    text-align: center;
    box-shadow: 0 0 0 0.08em rgba(0, 0, 0, 0.35);
  }
  .district,
  .label {
    min-width: 0;
    overflow: hidden;
    font-size: 0.72em;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .on-split {
    padding: 0.05em 0.4em;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.8);
    color: #f8fafc;
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.25em;
    min-height: 0;
    padding: 0.35em 0.45em 0.4em;
  }
  .title {
    font-size: 1.02em;
    font-weight: 900;
    overflow-wrap: anywhere;
  }
  .cash {
    margin: auto;
    font-size: 2.6em;
    font-weight: 900;
    letter-spacing: -0.03em;
  }
  .art {
    display: flex;
    margin: auto 0 0;
    opacity: 0.5;
  }
  .art :global(svg) {
    width: 1.7em;
    height: 1.7em;
  }
  .text {
    font-size: 0.78em;
    font-weight: 600;
    opacity: 0.95;
  }
  .full .text {
    font-size: 0.74em;
  }
  .full .art {
    display: none;
  }
  .full .text {
    margin-top: auto;
  }
  .ladder {
    display: flex;
    flex-direction: column;
    gap: 0.16em;
    margin-top: auto;
  }
  .rung {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.82em;
    opacity: 0.75;
  }
  .rung.top {
    opacity: 1;
  }
  .rung b {
    font-weight: 900;
  }
  .pips {
    display: inline-flex;
    gap: 0.16em;
  }
  .pips i {
    width: 0.55em;
    height: 0.55em;
    border-radius: 999px;
    box-shadow: inset 0 0 0 0.09em currentColor;
    opacity: 0.45;
  }
  .pips i.on {
    background: currentColor;
    opacity: 1;
  }
</style>
