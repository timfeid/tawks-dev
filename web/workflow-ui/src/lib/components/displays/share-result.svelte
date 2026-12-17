<script lang="ts">
  import { Download, ExternalLink, Image, Link, Share2 } from '@lucide/svelte';
  import * as DropdownMenu from '@tawks/ui/dropdown-menu/index.js';
  import * as look from '../../look';
  import { getContext } from 'svelte';
  import { toast } from 'svelte-sonner';
  import { getNestedValue } from '../../utils';
  import type { Props } from '../workflow-display.svelte';
  import type { WorkflowStateProvider } from '../../workflow';

  type Share = { path: string; title: string; text: string; image?: string };

  let { display, inputs, workflow }: Props = $props();

  const spec = $derived(
    typeof display.type !== 'string' && 'ShareResult' in display.type ? display.type.ShareResult : null,
  );
  const share = $derived((spec ? getNestedValue(inputs, spec.value) : null) as Share | null);
  const provider = getContext<WorkflowStateProvider | undefined>('workflow-provider');

  // A result that appears as the game changes is a game just finished; the host
  // app can mark it, such as with a celebration. Pages open a fresh instance on
  // every visit, so a result is remembered by its share link, not its instance,
  // and an old result opened later never counts.
  const FINISHED_KEY = 'tawks:finished-games';
  const JUST_FINISHED_MS = 15_000;
  $effect(() => {
    const instance = workflow?.instance_id;
    const updated = workflow?.updated_at ? Date.parse(workflow.updated_at) : NaN;
    if (!spec?.celebrate || !share || !instance) return;
    if (!(Date.now() - updated < JUST_FINISHED_MS)) return;
    const key = share.path || instance;
    try {
      const seen: string[] = JSON.parse(localStorage.getItem(FINISHED_KEY) ?? '[]');
      if (seen.includes(key)) return;
      localStorage.setItem(FINISHED_KEY, JSON.stringify([...seen, key].slice(-200)));
    } catch {
      return;
    }
    window.dispatchEvent(new CustomEvent('workflow:game-finished', { detail: { instance } }));
  });

  // Made ahead of the tap: Safari only lets a tap copy or open the share
  // sheet if nothing slow runs in between.
  let short = $state<{ path: string; url: string } | null>(null);
  $effect(() => {
    const path = share?.path;
    if (!path || !provider?.shortenLink || short?.path === path) return;
    provider
      .shortenLink(path)
      .then((url) => (short = { path, url }))
      .catch(() => {});
  });

  /** The desktop app's own origin is not a web address anyone else can open. */
  function webUrl(path: string) {
    const origin = window.location.protocol.startsWith('http') ? window.location.origin : 'https://tawks.app';
    return new URL(path, origin).toString();
  }

  async function send() {
    if (!share) return;
    const url = short?.path === share.path ? short.url : webUrl(share.path);
    if (navigator.share && matchMedia('(pointer: coarse)').matches) {
      try {
        await navigator.share({ title: share.title, text: share.text, url });
        return;
      } catch (e) {
        if ((e as Error).name === 'AbortError') return;
      }
    }
    try {
      await navigator.clipboard.writeText(`${share.text}\n${url}`);
      toast.success('Result copied, paste it anywhere');
    } catch {
      toast.error('Could not copy the result');
    }
  }

  // A page shared with its picture: the link is the page's own address, which
  // previews as that picture, so nothing here shortens it.
  const pageUrl = $derived(share ? webUrl(share.path) : '');
  const imageUrl = $derived(share?.image ? webUrl(share.image) : '');
  const canCopyImage = typeof ClipboardItem !== 'undefined' && !!navigator.clipboard?.write;
  const hasShareSheet = !!navigator.share && matchMedia('(pointer: coarse)').matches;

  function openOutside(url: string) {
    const opener = (window as unknown as { tawksOpenExternal?: (url: string) => void }).tawksOpenExternal;
    if (opener) opener(url);
    else window.open(url, '_blank', 'noopener,noreferrer');
  }

  function postOnX() {
    if (!share) return;
    const intent = new URL('https://twitter.com/intent/tweet');
    intent.searchParams.set('text', share.text);
    intent.searchParams.set('url', pageUrl);
    openOutside(intent.toString());
  }

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(pageUrl);
      toast.success('Link copied');
    } catch {
      toast.error('Could not copy the link');
    }
  }

  async function copyImage() {
    try {
      // The picture is handed over as a promise: Safari only lets a press copy if nothing is awaited first.
      const picture = fetch(imageUrl).then((res) => {
        if (!res.ok) throw new Error('no picture');
        return res.blob();
      });
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': picture })]);
      toast.success('Image copied');
    } catch {
      toast.error('Could not copy the image');
    }
  }

  function saveImage() {
    if (!share) return;
    if (new URL(imageUrl).origin !== window.location.origin) return openOutside(imageUrl);
    const link = document.createElement('a');
    link.href = imageUrl;
    link.download = `${share.path.split('/').filter(Boolean).pop() || 'card'}.png`;
    link.click();
  }

  async function openShareSheet() {
    if (!share) return;
    await navigator.share({ title: share.title, text: share.text, url: pageUrl }).catch(() => {});
  }
</script>

{#if share?.path && share.image}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger class={look.action.Secondary}>
      <Share2 class={look.iconSize.Small} />
      {spec?.label || 'Share'}
    </DropdownMenu.Trigger>
    <DropdownMenu.Content align="end" class={look.shareMenu}>
      <DropdownMenu.Item onclick={postOnX}><ExternalLink />Share on X</DropdownMenu.Item>
      <DropdownMenu.Item onclick={copyLink}><Link />Copy link</DropdownMenu.Item>
      {#if canCopyImage}
        <DropdownMenu.Item onclick={copyImage}><Image />Copy image</DropdownMenu.Item>
      {/if}
      <DropdownMenu.Item onclick={saveImage}><Download />Save image</DropdownMenu.Item>
      {#if hasShareSheet}
        <DropdownMenu.Separator />
        <DropdownMenu.Item onclick={openShareSheet}><Share2 />More ways to share</DropdownMenu.Item>
      {/if}
    </DropdownMenu.Content>
  </DropdownMenu.Root>
{:else if share?.path}
  <button
    type="button"
    class={'bg-primary text-primary-foreground inline-flex items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-sm font-bold'}
    onclick={send}
  >
    <Share2 class="size-4" />
    {spec?.label || 'Share result'}
  </button>
{/if}
