<script lang="ts">
  import type { TableCards, WorkflowDisplay as Display } from '@tawks/workflow-types';
  import RowScope from './row-scope.svelte';
  import { interpolate, rowKeys } from '../../utils';
  import { shown } from '../../member-names.svelte';
  import { cardInitials, photoAlt, pictureSrc, rowLink } from './table-cards';
  import { mediaUrl } from '../../media.js';
  import * as look from '../../look';
  import type { Props } from '../workflow-display.svelte';
  import WorkflowDisplay from '../workflow-display.svelte';

  let {
    cards,
    items,
    as,
    sectionKey,
    section,
    inputs,
    workflow,
  }: {
    cards: TableCards;
    items: unknown[];
    as: string;
    sectionKey?: string | null;
    section?: Display[];
    inputs: Props['inputs'];
    workflow: Props['workflow'];
  } = $props();

  let kind = $derived<'Cards' | 'List'>(cards.look === 'List' ? 'List' : 'Cards');
  let keys = $derived(rowKeys(items));
  // A picture that failed once stays on its initials instead of retrying on every update.
  let failed = $state<Record<string, true>>({});

  function openExternal(event: MouseEvent) {
    const href = (event.currentTarget as HTMLAnchorElement | null)?.href;
    const opener = (window as unknown as { tawksOpenExternal?: (url: string) => void }).tawksOpenExternal;
    if (href && opener) {
      event.preventDefault();
      opener(href);
    }
  }
</script>

{#snippet photo(scope: Record<string, unknown>, title: string)}
  {@const src = pictureSrc(interpolate(scope, cards.photo))}
  {@const pictured = !!src && !failed[src]}
  <span
    class={[look.cards.photoBox, look.cards.photo[kind], pictured ? look.cards.photoPicture : look.cards.photoInitials]}
    data-card-photo={pictured ? 'picture' : 'initials'}
  >
    {#if pictured}
      <img
        class={look.cards.photoImage}
        src={mediaUrl(src)}
        alt={photoAlt(scope, cards.photo)}
        loading="lazy"
        decoding="async"
        referrerpolicy="no-referrer"
        onerror={() => (failed[src] = true)}
      />
    {:else}
      <span aria-hidden="true">{cardInitials(title)}</span>
    {/if}
  </span>
{/snippet}

{#snippet words(scope: Record<string, unknown>, title: string, centered: boolean)}
  {@const logo = pictureSrc(interpolate(scope, cards.image))}
  <span class={look.cards.words}>
    <span class={look.cards.title}>{title}</span>
    {#if cards.subtitle || logo}
      <span class={[look.cards.subtitle, centered && look.cards.centered]}>
        {#if logo && !failed[logo]}
          <img
            class={look.cards.logo}
            src={mediaUrl(logo)}
            alt=""
            loading="lazy"
            decoding="async"
            referrerpolicy="no-referrer"
            onerror={() => (failed[logo] = true)}
          />
        {/if}
        {#if cards.subtitle}<span class="truncate">{shown(scope, cards.subtitle)}</span>{/if}
      </span>
    {/if}
  </span>
{/snippet}

{#snippet stats(scope: Record<string, unknown>)}
  {#each cards.stats ?? [] as stat}
    <span class={look.cards.stat}>
      <span class={look.cards.statValue[kind]}>{shown(scope, stat.value)}</span>
      <span class={look.cards.statLabel}>{shown(scope, stat.label)}</span>
    </span>
  {/each}
{/snippet}

{#snippet body(scope: Record<string, unknown>, title: string)}
  {#if kind === 'List'}
    {#if cards.rank}<span class={look.cards.rankLead}>{shown(scope, cards.rank)}</span>{/if}
    {@render photo(scope, title)}
    {@render words(scope, title, false)}
    {#if cards.stats?.length}<span class={look.cards.statsTrail}>{@render stats(scope)}</span>{/if}
  {:else}
    {#if cards.rank}<span class={look.cards.rankCorner}>{shown(scope, cards.rank)}</span>{/if}
    {@render photo(scope, title)}
    {@render words(scope, title, true)}
    {#if cards.stats?.length}<span class={look.cards.stats}>{@render stats(scope)}</span>{/if}
  {/if}
{/snippet}

<div class="@container w-full min-w-0">
  <div class={kind === 'List' ? look.cards.list : look.cards.grid} data-table-cards={kind}>
    {#each items as item, index (keys[index])}
      {@const scope = { ...inputs, [as]: item }}
      {#if sectionKey && shown(scope, sectionKey)}
        <div class={look.cards.section}>
          {#each section ?? [] as sectionItem}
            <WorkflowDisplay from="table" inputs={scope} {workflow} display={sectionItem} />
          {/each}
        </div>
      {:else}
        {@const title = shown(scope, cards.title)}
        {@const link = cards.link ? rowLink(interpolate(scope, cards.link)) : null}
        <RowScope>
          {#if link}
            <a
              href={link.href}
              class={[kind === 'List' ? look.cards.line : look.cards.card, look.cards.linked]}
              data-workflow-row
              data-card-link={link.external ? 'outside' : 'page'}
              aria-label={link.external ? `${title}, opens in a new tab` : title}
              target={link.external ? '_blank' : undefined}
              rel={link.external ? 'noopener noreferrer' : undefined}
              referrerpolicy={link.external ? 'no-referrer' : undefined}
              onclick={link.external ? openExternal : undefined}
            >
              {@render body(scope, title)}
            </a>
          {:else}
            <div class={kind === 'List' ? look.cards.line : look.cards.card} data-workflow-row>
              {@render body(scope, title)}
            </div>
          {/if}
        </RowScope>
      {/if}
    {/each}
  </div>
</div>
