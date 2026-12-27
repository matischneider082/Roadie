import test from 'node:test';
import assert from 'node:assert/strict';
import { reference, roomCode } from './static/reference.mjs';
test('official embed and canonical original URLs only, no tracking query', () => {
  assert.deepEqual(reference('https://youtu.be/abcdefghij1?si=x'), [
    'https://www.youtube-nocookie.com/embed/abcdefghij1',
    360,
    'https://www.youtube.com/watch?v=abcdefghij1',
  ]);
  assert.deepEqual(reference('https://www.youtube.com/watch?v=abcdefghij1&t=3'), [
    'https://www.youtube-nocookie.com/embed/abcdefghij1',
    360,
    'https://www.youtube.com/watch?v=abcdefghij1',
  ]);
  assert.deepEqual(reference('https://music.apple.com/us/album/test/123?i=456&x=y'), [
    'https://embed.music.apple.com/us/album/test/123?i=456',
    300,
    'https://music.apple.com/us/album/test/123?i=456',
  ]);
  assert.deepEqual(reference('https://open.spotify.com/track/0123456789abcdefABCDEF?si=x'), [
    'https://open.spotify.com/embed/track/0123456789abcdefABCDEF',
    232,
    'https://open.spotify.com/track/0123456789abcdefABCDEF',
  ]);
  const misleading = new URL('https://example.org/abcdefghij1');
  misleading.username = 'youtu.be';
  const withCreds = new URL('https://youtu.be/abcdefghij1');
  withCreds.username = 'user';
  withCreds.password = 'pass';
  for (const url of [
    'http://youtu.be/abcdefghij1',
    'javascript:alert(1)',
    'data:text/html,<script>alert(1)</script>',
    'https://open.spotify.com.fake.org/album/123',
    'https://open.spotify.com:8443/track/0123456789abcdefABCDEF',
    withCreds.href,
    'https://youtu.be/abcdefghij1\n',
    misleading.href,
    'https://music.apple.com/us/album/test/../bad/../abc?i=x',
    'https://music.apple.com/us/album/%3Cscript%3E/123',
    'https://music.apple.com/us/album/%22bad%22/123',
    'https://youtube.com/watch?v=bad',
  ])
    assert.throws(() => reference(url));
});
test('roomCode reconstructs valid 32-hex invite codes and falls back on unsafe hashes', () => {
  const valid = '0123456789abcdef0123456789abcdef';
  const fallback = () => 'ffffffffffffffffffffffffffffffff';
  assert.equal(roomCode(valid, fallback), valid);
  for (const bad of [
    '',
    '0123456789abcdef0123456789abcde',
    '0123456789abcdef0123456789abcdef0',
    '0123456789ABCDEF0123456789ABCDEF',
    '../0123456789abcdef0123456789abc',
    '0123456789abcdef0123456789abcd?x',
    null,
  ]) {
    assert.equal(roomCode(bad, fallback), fallback());
  }
});
