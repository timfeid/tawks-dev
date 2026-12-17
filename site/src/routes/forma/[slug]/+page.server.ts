import { error } from '@sveltejs/kit';
import {
  findFormaDoc,
  formaDocs,
  formaHeadings,
  formaNavGroups,
  renderFormaDoc,
} from '$lib/forma-docs';

export function entries() {
  return formaDocs.map((d) => ({ slug: d.slug }));
}

export function load({ params }) {
  const doc = findFormaDoc(params.slug);
  if (!doc) error(404, 'No such page');
  const index = formaDocs.indexOf(doc);
  return {
    slug: doc.slug,
    title: doc.title,
    section: doc.section,
    html: renderFormaDoc(doc),
    toc: formaHeadings(doc),
    groups: formaNavGroups(),
    prev: formaDocs[index - 1]
      ? { slug: formaDocs[index - 1].slug, title: formaDocs[index - 1].title }
      : null,
    next: formaDocs[index + 1]
      ? { slug: formaDocs[index + 1].slug, title: formaDocs[index + 1].title }
      : null,
  };
}
