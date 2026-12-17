import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cardInitials, photoAlt, pictureSrc, rowLink } from './table-cards.ts';

test('a picture is only ever a whole https address from the row', () => {
  assert.equal(
    pictureSrc(' https://assets.nhle.com/mugs/nhl/20252026/EDM/8478402.png '),
    'https://assets.nhle.com/mugs/nhl/20252026/EDM/8478402.png',
  );
  for (const bad of ['', 'http://assets.nhle.com/x.png', 'javascript:alert(1)', 'data:image/png;base64,AAAA', '//evil.example/x.png', 'https://a.example/x.png onerror=alert(1)', null, undefined, 7]) {
    assert.equal(pictureSrc(bad), '', String(bad));
  }
  assert.equal(pictureSrc('{p.photo}'), '', 'a template left unfilled loads nothing');
});

test('initials stand in for a missing picture', () => {
  assert.equal(cardInitials('Connor McDavid'), 'CM');
  assert.equal(cardInitials('Nathan  MacKinnon'), 'NM');
  assert.equal(cardInitials('Pelé'), 'P');
  assert.equal(cardInitials('J. T. Miller'), 'JM');
  assert.equal(cardInitials('  '), '?');
  assert.equal(cardInitials('#97'), '9');
});

test('a row links inside Tawks in place and outside in a new tab, and nowhere else', () => {
  assert.deepEqual(rowLink('/niche/hockey/tonight/player/connor-mcdavid-8478402'), {
    href: '/niche/hockey/tonight/player/connor-mcdavid-8478402',
    external: false,
  });
  assert.deepEqual(rowLink('/niche/hockey/tonight'), { href: '/niche/hockey/tonight', external: false });
  assert.deepEqual(rowLink(' https://www.nhl.com/player/8478402 '), { href: 'https://www.nhl.com/player/8478402', external: true });
  for (const bad of ['', 'javascript:alert(1)', '//evil.example/x', '/\\evil.example', 'http://www.nhl.com/x', '/niche/../x', '/niche/a/b/c', '/settings', 'data:text/html,x', '{p.player_link}', null, 7]) {
    assert.equal(rowLink(bad), null, String(bad));
  }
});

test("a card's photo is described by the row's field of the same name with _alt on the end", () => {
  const scope = { r: { photo: 'https://cdn.tawks.app/form-photos/u/a.jpg', photo_alt: ' Lasagna in a glass dish ' } };
  assert.equal(photoAlt(scope, '{r.photo}'), 'Lasagna in a glass dish');
  assert.equal(photoAlt({ r: { photo: 'x' } }, '{r.photo}'), '');
  assert.equal(photoAlt(scope, 'https://cdn.tawks.app/{r.photo}'), '');
  assert.equal(photoAlt(scope, null), '');
});
