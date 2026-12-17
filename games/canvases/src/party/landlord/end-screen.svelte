<script lang="ts">
  import { Coins, Crown, KeyRound } from '@lucide/svelte';
  import type { CharacterDef } from '../protocol';
  import SeatPortrait from '../table/seat-portrait.svelte';
  import District from './district.svelte';
  import { fullDistricts } from './moves';
  import { describe, type LandlordView } from './rules';

  /** Who won, the three districts that did it, the play that finished it and where everyone else stood. */
  let {
    view,
    roster,
    lobbyIn,
    onclose,
  }: {
    view: LandlordView;
    roster: Map<string, CharacterDef>;
    /** Seconds until the room goes back to its lobby, or null once it has. */
    lobbyIn: number | null;
    onclose: () => void;
  } = $props();

  const winner = $derived(view.phase.kind === 'over' ? view.phase.winner : 0);
  const mine = $derived(winner === view.me);
  const name = (seat: number) => view.seats[seat]?.name ?? 'Someone';
  const look = (seat: number) => roster.get(view.seats[seat]?.character ?? '');
  const champion = $derived(view.players[winner]);
  const winning = $derived((champion?.sets ?? []).filter((s) => s.complete));
  const finisher = $derived(view.log.find((entry) => entry.type !== 'over' && entry.type !== 'turn'));
  const standings = $derived(
    [...view.players].sort(
      (a, b) =>
        Number(b.seat === winner) - Number(a.seat === winner) ||
        fullDistricts(b) - fullDistricts(a) ||
        b.sets.flatMap((s) => s.cards).length - a.sets.flatMap((s) => s.cards).length ||
        b.bank_total - a.bank_total,
    ),
  );
</script>

<div class="scrim solid">
  <div class="sheet wide" role="dialog" aria-label="Game over">
    <header>
      <span class="champ"><SeatPortrait character={look(winner)} name={name(winner)} ring="#fbbf24" /></span>
      <div>
        <h2><Crown /> {mine ? 'You win' : `${name(winner)} wins`}</h2>
        <p>
          {mine ? 'You own' : `${name(winner)} owns`} three full districts, which ends the game at once.
        </p>
      </div>
    </header>

    <div class="districts">
      {#each winning as set, i (i)}
        <District {set} />
      {/each}
    </div>
    {#if finisher}
      <p class="finish"><b>The play that finished it:</b> {describe(finisher, view.seats)}</p>
    {/if}

    <table>
      <thead>
        <tr><th></th><th>Full districts</th><th>Deeds</th><th>Bank</th></tr>
      </thead>
      <tbody>
        {#each standings as player (player.seat)}
          <tr class:me={player.seat === view.me}>
            <td class="who">
              <SeatPortrait character={look(player.seat)} name={name(player.seat)} />
              <span>{name(player.seat)}{player.seat === view.me ? ' (you)' : ''}</span>
            </td>
            <td><b>{fullDistricts(player)}</b> of 3</td>
            <td><span class="num"><KeyRound /> {player.sets.flatMap((s) => s.cards).length}</span></td>
            <td><span class="num"><Coins /> ${player.bank_total}</span></td>
          </tr>
        {/each}
      </tbody>
    </table>

    <footer>
      {#if lobbyIn !== null}
        <span class="soon">Back to the lobby in {Math.ceil(lobbyIn)}s. This stays up until you close it.</span>
      {:else}
        <span class="soon">The table is back in its lobby.</span>
      {/if}
      <button class="btn go" disabled={lobbyIn !== null} onclick={onclose}>Back to the lobby</button>
    </footer>
  </div>
</div>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 0.9em;
  }
  .champ {
    --portrait: 5em;
    display: flex;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 0.35em;
    margin: 0;
    font-size: 2em;
    font-weight: 900;
    color: #fcd34d;
  }
  h2 :global(svg) {
    width: 1em;
    height: 1em;
  }
  p {
    margin: 0.2em 0 0;
    color: rgba(255, 255, 255, 0.8);
  }
  .districts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(9.5em, 1fr));
    gap: 0.5em;
    align-items: start;
  }
  .finish {
    margin: 0;
    padding: 0.5em 0.7em;
    border-radius: 0.5em;
    background: rgba(255, 255, 255, 0.07);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    padding: 0.2em 0.5em;
    font-size: 0.8em;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-align: left;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.5);
  }
  td {
    padding: 0.3em 0.5em;
    border-top: 0.07em solid rgba(255, 255, 255, 0.1);
    white-space: nowrap;
  }
  .num {
    display: inline-flex;
    align-items: center;
    gap: 0.3em;
  }
  .num :global(svg) {
    opacity: 0.7;
  }
  tr.me td {
    background: rgba(255, 255, 255, 0.07);
  }
  .who {
    --portrait: 1.9em;
    display: flex;
    align-items: center;
    gap: 0.5em;
    font-weight: 700;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.6em;
  }
  .soon {
    color: rgba(255, 255, 255, 0.6);
  }
</style>
