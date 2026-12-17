<script lang="ts" module>
  let lastId = 0;
</script>

<script lang="ts">
  import { Button } from '@tawks/ui/button/index.js';
  import { Label } from '@tawks/ui/label/index.js';
  import { interpolate } from '../../utils.js';
  import { mediaUrl } from '../../media.js';
  import { photoUploader, uploadedPhoto } from '../../photo-upload';
  import * as look from '../../look';
  import type { Props } from '../workflow-input.svelte';

  let { input, inputs, changed, value, readonly }: Props = $props();

  let photo = $derived.by(() => {
    if (typeof input.input.type === 'string' || !('Photo' in input.input.type)) return;
    return input.input.type.Photo;
  });

  let label = $derived(photo?.label ? interpolate(inputs, photo.label) : '');
  let url = $derived(typeof value === 'string' ? value : '');
  let uploading = $state(false);
  let problem = $state('');
  let described = $state<{ url: string; alt: string }>({ url: '', alt: '' });
  let alt = $derived(url && described.url === url ? described.alt : '');
  let lastRead = '';
  let picker = $state<HTMLInputElement>();
  const pickerId = `workflow-photo-${++lastId}`;
  const upload = photoUploader();

  async function picked(event: Event) {
    const target = event.currentTarget as HTMLInputElement;
    const file = target.files?.[0];
    target.value = '';
    if (!file || !upload) return;
    uploading = true;
    problem = '';
    try {
      const uploaded = uploadedPhoto(await upload(file, { readText: !!photo?.read_into }));
      described = { url: uploaded.url, alt: uploaded.alt ?? '' };
      changed?.(uploaded.url);
      if (uploaded.text) fillReadText(uploaded.text);
    } catch {
      problem = 'That photo did not upload. Try another one.';
    } finally {
      uploading = false;
    }
  }

  /** Words from the picture go in the field only while the member hasn't typed there. */
  function fillReadText(text: string) {
    const target = photo?.read_into;
    const form = picker?.closest('form');
    if (!target || !form) return;
    const field = [...form.querySelectorAll<HTMLElement>('[data-input-id]')]
      .find((wrapper) => wrapper.dataset.inputId === target)
      ?.querySelector<HTMLTextAreaElement | HTMLInputElement>('textarea, input[type="text"], input:not([type])');
    if (!field || field.readOnly || (field.value.trim() !== '' && field.value !== lastRead)) return;
    field.value = text;
    lastRead = text;
    field.dispatchEvent(new Event('input', { bubbles: true }));
  }
</script>

{#if photo}
  <div class={look.field}>
    {#if label}<Label for={pickerId}>{label}</Label>{/if}
    <!-- The form reads values from the DOM, so the address sits in the first input. -->
    <input
      type="hidden"
      data-input-clears
      value={url}
      oninput={() => changed?.('')}
    />
    <input
      bind:this={picker}
      id={pickerId}
      class="sr-only"
      type="file"
      accept="image/png,image/jpeg,image/gif,image/webp,image/avif"
      disabled={readonly || uploading || !upload}
      aria-required={input.input.required}
      onchange={picked}
    />
    {#if upload}
      <div class={look.photoInput.row}>
        {#if url}
          <img class={look.photoInput.preview} src={mediaUrl(url)} alt={alt || label || 'Your photo'} />
        {/if}
        <Button
          type="button"
          variant="secondary"
          disabled={readonly || uploading}
          onclick={() => picker?.click()}
        >
          {uploading ? (photo.read_into ? 'Reading the photo' : 'Uploading') : url ? 'Change photo' : 'Add photo'}
        </Button>
        {#if url && !input.input.required}
          <Button type="button" variant="ghost" disabled={readonly || uploading} onclick={() => changed?.('')}>
            Remove
          </Button>
        {/if}
      </div>
    {:else}
      <p class={look.photoInput.note}>Photos can't be added here.</p>
    {/if}
    {#if problem}<p class={look.photoInput.error} role="alert">{problem}</p>{/if}
    {#if alt}
      <div data-input-id={`${input.id}_alt`} class="contents">
        <input type="hidden" value={alt} />
      </div>
    {/if}
  </div>
{/if}
