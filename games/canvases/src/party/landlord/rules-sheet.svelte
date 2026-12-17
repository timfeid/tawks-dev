<script lang="ts">
  import { X } from '@lucide/svelte';
  import CardFace from './card-face.svelte';
  import { CATALOG, GROUPS, GROUP_INFO, cardText, cardTitle, inkOn, type CardSpec } from './rules';

  let { onclose }: { onclose: () => void } = $props();

  /** One of each kind of card that is not a plain deed or cash, with how many are in the deck. */
  const kinds = (() => {
    const seen = new Map<string, { spec: CardSpec; count: number }>();
    for (const spec of CATALOG) {
      if (spec.kind.kind === 'property' || spec.kind.kind === 'cash') continue;
      const key =
        spec.kind.kind === 'wild'
          ? `${spec.kind.kind}:${spec.kind.groups.length ? 'two' : 'any'}`
          : spec.kind.kind;
      const entry = seen.get(key);
      if (entry) entry.count += 1;
      else seen.set(key, { spec, count: 1 });
    }
    return [...seen.values()];
  })();

  const pairs = CATALOG.flatMap((spec) =>
    spec.kind.kind === 'wild' && spec.kind.groups.length
      ? [`${spec.kind.groups.map((g) => GROUP_INFO[g].title).join(' or ')} ($${spec.value})`]
      : [],
  );
  const isPair = (spec: CardSpec) => spec.kind.kind === 'wild' && spec.kind.groups.length > 0;

  const cash = (() => {
    const counts = new Map<number, number>();
    for (const spec of CATALOG) {
      if (spec.kind.kind === 'cash') counts.set(spec.value, (counts.get(spec.value) ?? 0) + 1);
    }
    return [...counts].map(([value, n]) => `${n} of $${value}`).join(', ');
  })();
</script>

<div class="scrim">
  <div class="sheet wide" role="dialog" aria-label="How Landlord plays">
    <header>
      <h2>How Landlord plays</h2>
      <button class="btn ghost icon" aria-label="Close" onclick={onclose}><X /></button>
    </header>
    <div class="scroll">
      <ol>
        <li><b>Goal.</b> Be the first to own three full districts. A district is full when you hold every deed in it.</li>
        <li>
          <b>Your turn.</b> You draw 2 cards, then make up to 3 plays. A play is one of: lay a deed on your table, put a
          card in your bank as money, or use an action card. Then end your turn. Over 7 cards in hand, you discard down
          to 7.
        </li>
        <li>
          <b>The opening round.</b> Going first is an edge, so the first player gets 1 play on the first turn and the
          second gets 2. The later half of the table is dealt 6 cards instead of 5.
        </li>
        <li>
          <b>Rent.</b> Rent Day charges every rival the rent on one of your districts. A Rent Notice charges one rival
          double. Rent grows with every deed in the district, and a Renovation adds $2 to it.
        </li>
        <li>
          <b>Paying.</b> Rent and charges are paid from your bank or with loose deeds from your table, never from your
          hand. Nobody gives change. If you cannot cover it you hand over what you can and the rest is forgiven.
        </li>
        <li>
          <b>Answering.</b> When a rival's action is aimed at you and you hold Lawyer Up, you are asked whether to cancel
          it. They may answer back with their own.
        </li>
        <li>
          <b>Safe districts.</b> A full district is safe from deals, swaps and debts. Only Hostile Takeover takes it,
          whole, and its Renovation does not go along.
        </li>
      </ol>

      <h3>Districts</h3>
      <div class="districts">
        {#each GROUPS as g (g)}
          {@const info = GROUP_INFO[g]}
          <div class="row">
            <span class="tag" style:background={info.color} style:color={inkOn(info.color)}>{info.title}</span>
            <span>{info.size} deeds</span>
            <span class="rents">
              rent {info.rents.map((r) => `$${r}`).join(' / ')}

            </span>
          </div>
        {/each}
      </div>

      <h3>Cards</h3>
      <p class="money">Cash: {cash}. Any card but a deed can go in your bank instead, for the value in its corner.</p>
      <div class="cards">
        {#each kinds as { spec, count } (spec.id)}
          <div class="entry">
            <CardFace id={spec.id} />
            <div>
              {#if isPair(spec)}
                <b>{cardTitle(spec)}</b> <small>{count} in the deck, one for each pair</small>
                <p>A deed for either of two districts. Move it between them for free on your turn: {pairs.join(', ')}.</p>
              {:else}
                <b>{cardTitle(spec)}</b> <small>{count} in the deck, banks for ${spec.value}</small>
                <p>{cardText(spec)}</p>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h2 {
    margin: 0;
    font-size: 1.4em;
    font-weight: 900;
  }
  h3 {
    margin: 0.9em 0 0.4em;
    font-size: 0.85em;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.6);
  }
  .scroll {
    min-height: 0;
    overflow-y: auto;
    padding-right: 0.3em;
  }
  ol {
    display: flex;
    flex-direction: column;
    gap: 0.4em;
    margin: 0;
    padding-left: 1.3em;
    color: rgba(255, 255, 255, 0.85);
  }
  .districts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17em, 1fr));
    gap: 0.3em 0.9em;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.6em;
    white-space: nowrap;
  }
  .tag {
    width: 9.5em;
    padding: 0.1em 0.5em;
    border-radius: 0.35em;
    font-weight: 800;
  }
  .rents {
    color: rgba(255, 255, 255, 0.7);
  }
  .rents i {
    margin-left: 0.4em;
    color: rgba(255, 255, 255, 0.45);
  }
  .money {
    margin: 0 0 0.6em;
    color: rgba(255, 255, 255, 0.8);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(18em, 1fr));
    gap: 0.6em 1em;
    --cw: 4.6em;
  }
  .entry {
    display: flex;
    gap: 0.6em;
    align-items: flex-start;
  }
  .entry small {
    color: rgba(255, 255, 255, 0.55);
  }
  .entry p {
    margin: 0.2em 0 0;
    color: rgba(255, 255, 255, 0.8);
  }
</style>
