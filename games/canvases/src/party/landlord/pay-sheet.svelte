<script lang="ts">
  import { TriangleAlert } from '@lucide/svelte';
  import Countdown from '../table/countdown.svelte';
  import CardFace from './card-face.svelte';
  import District from './district.svelte';
  import { cheapestPayment } from './moves';
  import { card, type LandlordPlayer } from './rules';

  /** Settling a debt: what is owed and why, what you could hand over, and what the choice costs you. */
  let {
    me,
    creditor,
    amount,
    what,
    options,
    seconds,
    total,
    onpay,
  }: {
    me: LandlordPlayer;
    creditor: string;
    amount: number;
    what: string;
    options: number[];
    seconds: number;
    total: number;
    onpay: (cards: number[]) => void;
  } = $props();

  const suggested = $derived(cheapestPayment(me, amount).filter((id) => options.includes(id)));
  let picked = $state<number[] | null>(null);
  const chosen = $derived(picked ?? suggested);
  const toggle = (id: number) =>
    (picked = chosen.includes(id) ? chosen.filter((c) => c !== id) : [...chosen, id]);

  const sum = $derived(chosen.reduce((n, id) => n + card(id).value, 0));
  const everything = $derived(chosen.length === options.length);
  const enough = $derived(sum >= amount || everything);
  const bank = $derived([...me.bank].sort((a, b) => card(b).value - card(a).value));
  const sets = $derived(me.sets.filter((s) => s.cards.some((id) => options.includes(id))));
  const deedsGiven = $derived(chosen.filter((id) => !me.bank.includes(id)).length);
</script>

<div class="scrim">
  <div class="sheet" role="dialog" aria-label="Pay a debt">
    <header>
      <h2>You owe {creditor} ${amount}</h2>
      <p>
        For {what}. Pay from your bank or with loose deeds. Full districts are safe, cards in your hand cannot pay, and
        no change is given.
      </p>
      <Countdown {seconds} {total} bar />
    </header>

    <div class="pool">
      <h3>Your bank <small>${me.bank_total}</small></h3>
      {#if bank.length}
        <div class="cash">
          {#each bank as id (id)}
            <button class="money" class:on={chosen.includes(id)} aria-pressed={chosen.includes(id)} onclick={() => toggle(id)}>
              <CardFace {id} />
            </button>
          {/each}
        </div>
      {:else}
        <p class="empty">Nothing banked, so this one is paid in deeds.</p>
      {/if}
      {#if sets.length}
        <h3>Your deeds <small>they move to {creditor}'s table</small></h3>
        <div class="deeds">
          {#each sets as set, i (i)}
            <District {set} pickDeed={toggle} pickable={options} {chosen} />
          {/each}
        </div>
      {/if}
    </div>

    <footer>
      <div class="tally" class:short={!enough}>
        <b>${sum} of ${amount}</b>
        {#if !enough}
          <span>Pick ${amount - sum} more.</span>
        {:else if everything && sum < amount}
          <span>That is everything outside your full districts. The rest is forgiven.</span>
        {:else if sum > amount}
          <span class="warn"><TriangleAlert /> ${sum - amount} over, and it is not handed back.</span>
        {:else}
          <span>Exactly covered.</span>
        {/if}
        {#if deedsGiven}
          <span class="warn"><TriangleAlert /> Gives away {deedsGiven} {deedsGiven === 1 ? 'deed' : 'deeds'}.</span>
        {/if}
      </div>
      <button class="btn ghost" onclick={() => (picked = null)} disabled={picked === null}>Cheapest</button>
      <button class="btn go" disabled={!enough || !chosen.length} onclick={() => onpay(chosen)}>Pay ${sum}</button>
    </footer>
    <p class="clock-note">If the clock runs out the cheapest payment is made for you.</p>
  </div>
</div>

<style>
  header h2 {
    margin: 0;
    font-size: 1.5em;
    font-weight: 900;
    color: #fecaca;
  }
  header p {
    margin: 0.2em 0 0.5em;
    color: rgba(255, 255, 255, 0.75);
  }
  .pool {
    display: flex;
    flex-direction: column;
    gap: 0.4em;
    min-height: 0;
    overflow-y: auto;
    padding: 0.2em;
  }
  h3 {
    margin: 0.3em 0 0;
    font-size: 0.85em;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.6);
  }
  h3 small {
    margin-left: 0.5em;
    font-size: 1em;
    letter-spacing: 0;
    text-transform: none;
    color: rgba(255, 255, 255, 0.5);
  }
  .cash {
    display: flex;
    flex-wrap: wrap;
    gap: 0.45em;
    --cw: 4.4em;
  }
  .money {
    padding: 0;
    border: 0;
    border-radius: 0.5em;
    background: none;
    cursor: pointer;
    opacity: 0.6;
    transition: transform 0.12s;
  }
  .money:hover,
  .money:focus-visible {
    opacity: 0.9;
    outline: none;
  }
  .money.on {
    opacity: 1;
    transform: translateY(-0.3em);
    box-shadow: 0 0 0 0.18em #fde047;
  }
  .deeds {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10.5em, 1fr));
    gap: 0.45em;
    align-items: start;
  }
  .empty {
    margin: 0;
    color: rgba(255, 255, 255, 0.6);
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5em;
    padding-top: 0.6em;
    border-top: 0.07em solid rgba(255, 255, 255, 0.12);
  }
  .tally {
    display: flex;
    flex: 1 1 12em;
    flex-direction: column;
    gap: 0.1em;
    min-width: 0;
  }
  .tally b {
    font-size: 1.3em;
    font-weight: 900;
    color: #bbf7d0;
  }
  .tally.short b {
    color: #fca5a5;
  }
  .warn {
    display: flex;
    align-items: center;
    gap: 0.3em;
    color: #fde68a;
  }
  .warn :global(svg) {
    width: 1em;
    height: 1em;
    flex: none;
  }
  .clock-note {
    margin: 0.4em 0 0;
    font-size: 0.85em;
    color: rgba(255, 255, 255, 0.5);
  }
</style>
