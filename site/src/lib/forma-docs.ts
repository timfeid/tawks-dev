import MarkdownIt from 'markdown-it';
import { anchor, highlight } from './docs';

const files = import.meta.glob('../../../docs/forma/*.md', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

export type FormaDocSection = 'Getting Started' | 'The Framework' | 'Tawks Desktop Client';

export type FormaDoc = {
  slug: string;
  title: string;
  section: FormaDocSection;
  markdown: string;
};

const SECTION_BY_SLUG: Record<string, FormaDocSection> = {
  overview: 'Getting Started',
  'getting-started': 'Getting Started',
  language: 'The Framework',
  styling: 'The Framework',
  reactivity: 'The Framework',
  rendering: 'The Framework',
  'desktop-client': 'Tawks Desktop Client',
  emulator: 'Tawks Desktop Client',
};

export const FORMA_SECTIONS: FormaDocSection[] = [
  'Getting Started',
  'The Framework',
  'Tawks Desktop Client',
];

function slugOf(file: string): string | null {
  const name = file.split('/').pop() ?? '';
  const match = /^\d+-([a-z0-9-]+)\.md$/.exec(name);
  return match ? match[1] : null;
}

export const formaDocs: FormaDoc[] = Object.entries(files)
  .sort(([a], [b]) => a.localeCompare(b))
  .flatMap(([file, markdown]) => {
    const slug = slugOf(file);
    if (!slug) return [];
    const title = /^#\s+(.+)$/m.exec(markdown)?.[1].trim() ?? slug;
    const section = SECTION_BY_SLUG[slug] ?? 'The Framework';
    return [{ slug, title, section, markdown }];
  });

const bySlug = new Map(formaDocs.map((d) => [d.slug, d]));
const fileToSlug = new Map(
  Object.keys(files).flatMap((file) => {
    const slug = slugOf(file);
    return slug ? [[file.split('/').pop()!, slug] as const] : [];
  }),
);

function uniqueAnchor(text: string, env: { seen?: Map<string, number> }): string {
  env.seen ??= new Map();
  const id = anchor(text);
  const count = env.seen.get(id) ?? 0;
  env.seen.set(id, count + 1);
  return count ? `${id}-${count + 1}` : id;
}

const md = new MarkdownIt({ html: false, linkify: true, highlight });

const linkOpen =
  md.renderer.rules.link_open ?? ((tokens, i, options, _env, self) => self.renderToken(tokens, i, options));
md.renderer.rules.link_open = (tokens, i, options, env, self) => {
  const href = tokens[i].attrGet('href') ?? '';
  const [file, hash] = href.split('#');
  const slug = fileToSlug.get(file.replace(/^\.\//, ''));
  if (slug) {
    tokens[i].attrSet('href', `/forma/${slug}${hash ? `#${hash}` : ''}`);
  } else if (/^\.\.\/\d+-([a-z0-9-]+)\.md$/.test(file)) {
    const docSlug = /^\.\.\/\d+-([a-z0-9-]+)\.md$/.exec(file)![1];
    tokens[i].attrSet('href', `/docs/${docSlug}${hash ? `#${hash}` : ''}`);
  } else if (/^https?:/.test(href)) {
    tokens[i].attrSet('target', '_blank');
    tokens[i].attrSet('rel', 'noopener noreferrer');
  }
  return linkOpen(tokens, i, options, env, self);
};

const headingOpen =
  md.renderer.rules.heading_open ?? ((tokens, i, options, _env, self) => self.renderToken(tokens, i, options));
md.renderer.rules.heading_open = (tokens, i, options, env, self) => {
  const inline = tokens[i + 1];
  if (inline?.type === 'inline') tokens[i].attrSet('id', uniqueAnchor(inline.content, env));
  return headingOpen(tokens, i, options, env, self);
};

export function findFormaDoc(slug: string): FormaDoc | undefined {
  return bySlug.get(slug);
}

export function renderFormaDoc(doc: FormaDoc): string {
  return md.render(doc.markdown, {});
}

export function formaHeadings(doc: FormaDoc): { level: number; text: string; id: string }[] {
  const env = {};
  return md.parse(doc.markdown, {}).flatMap((t, i, all) => {
    if (t.type !== 'heading_open') return [];
    const id = uniqueAnchor(all[i + 1].content, env);
    return t.tag === 'h2' || t.tag === 'h3' ? [{ level: Number(t.tag[1]), text: all[i + 1].content, id }] : [];
  });
}

export function formaNavGroups(): { section: FormaDocSection; items: { slug: string; title: string }[] }[] {
  return FORMA_SECTIONS.map((section) => ({
    section,
    items: formaDocs.filter((d) => d.section === section).map((d) => ({ slug: d.slug, title: d.title })),
  })).filter((g) => g.items.length > 0);
}
