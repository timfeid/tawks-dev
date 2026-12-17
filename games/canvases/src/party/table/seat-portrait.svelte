<script lang="ts">
  import { characterAppearanceKey } from '../appearance';
  import type { CharacterDef } from '../protocol';
  import { portrait } from './portraits';

  /** A seat's Tawkathon character as a round portrait; `ring` colours its border. */
  let {
    character,
    name,
    ring = null,
    away = false,
  }: {
    character: CharacterDef | null | undefined;
    name: string;
    ring?: string | null;
    away?: boolean;
  } = $props();

  const look = $derived(character ? characterAppearanceKey(character) : '');
  let still = $state<{ look: string; src: string } | null>(null);

  $effect(() => {
    const wanted = look;
    const def = character;
    if (!wanted || !def) return;
    let live = true;
    void portrait(def).then((src) => {
      if (live && src) still = { look: wanted, src };
    });
    return () => {
      live = false;
    };
  });

  const src = $derived(still && still.look === look ? still.src : null);
</script>

<span class="seat-portrait" class:away style:--ring={ring ?? 'rgba(255,255,255,0.22)'}>
  {#if src}
    <img {src} alt="" draggable="false" />
  {:else}
    <span class="initial" style:background={character?.body ?? '#475569'}>{name.slice(0, 1).toUpperCase()}</span>
  {/if}
</span>

<style>
  .seat-portrait {
    display: inline-flex;
    flex: none;
    width: var(--portrait, 2.5em);
    height: var(--portrait, 2.5em);
    border-radius: 999px;
    overflow: hidden;
    background: radial-gradient(circle at 50% 35%, #334155, #0f172a);
    box-shadow: 0 0 0 0.14em var(--ring);
  }
  .seat-portrait.away {
    filter: grayscale(0.9) brightness(0.7);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .initial {
    display: flex;
    width: 100%;
    height: 100%;
    align-items: center;
    justify-content: center;
    font-weight: 800;
    color: #0f172a;
  }
</style>
