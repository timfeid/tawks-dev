import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chapterAt, chaptersFrom, clock, isHubVideo, sameOrigin } from './video-source.ts';

test('only a playlist at a hub video address is played as one', () => {
  assert.ok(isHubVideo('https://rspc.tawks.app/attachments/videos/kta-videos/trump-corruption/master.m3u8'));
  assert.ok(isHubVideo('http://localhost:20800/attachments/videos/c/v/master.m3u8?t=pass'));
  for (const other of [
    'https://v.redd.it/abc/HLSPlaylist.m3u8',
    'https://rspc.tawks.app/attachments/ATT-1',
    'https://rspc.tawks.app/attachments/videos/c/v/poster.jpg',
    '/attachments/videos/c/v/master.m3u8',
    '',
  ]) {
    assert.equal(isHubVideo(other), false, other);
  }
});

test('the cookie goes only to the address the playlist came from', () => {
  const src = 'https://rspc.tawks.app/attachments/videos/c/v/master.m3u8';
  assert.ok(sameOrigin('720p.m3u8', src));
  assert.ok(sameOrigin('https://rspc.tawks.app/attachments/videos/c/v/720p.m3u8?t=x', src));
  assert.equal(sameOrigin('https://cdn.tawks.app/hub-private/videos/c/v/720p.mp4?Signature=x', src), false);
});

test('chapters are kept in order, and the playing one is the last started', () => {
  const chapters = chaptersFrom([
    { title: 'Qatar', start: 315.6 },
    { title: 'Open', start: 0 },
    { title: '', start: 10 },
    { title: 'Broken', start: 'x' },
    { title: 'Title', start: 34.467 },
  ]);
  assert.deepEqual(chapters.map((c) => c.title), ['Open', 'Title', 'Qatar']);
  assert.equal(chapterAt(chapters, 0)?.title, 'Open');
  assert.equal(chapterAt(chapters, 34.3)?.title, 'Title');
  assert.equal(chapterAt(chapters, 400)?.title, 'Qatar');
  assert.equal(chapterAt([], 3), undefined);
  assert.deepEqual(chaptersFrom(null), []);
});

test('times read as a clock', () => {
  assert.equal(clock(0), '0:00');
  assert.equal(clock(59.9), '0:59');
  assert.equal(clock(765.03), '12:45');
  assert.equal(clock(3725), '1:02:05');
});
