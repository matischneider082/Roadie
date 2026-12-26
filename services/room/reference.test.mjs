import test from 'node:test';
import assert from 'node:assert/strict';
import { reference } from './static/reference.mjs';
test('official embed URLs only, no tracking query', () => {
  assert.equal(
    reference('https://youtu.be/abcdefghij1?si=x')[0],
    'https://www.youtube-nocookie.com/embed/abcdefghij1'
  );
  assert.equal(
    reference('https://www.youtube.com/watch?v=abcdefghij1&t=3')[0],
    'https://www.youtube-nocookie.com/embed/abcdefghij1'
  );
  assert.equal(
    reference('https://music.apple.com/us/album/test/123?i=456&x=y')[0],
    'https://embed.music.apple.com/us/album/test/123?i=456'
  );
  assert.equal(
    reference('https://open.spotify.com/track/0123456789abcdefABCDEF?si=x')[0],
    'https://open.spotify.com/embed/track/0123456789abcdefABCDEF'
  );
  const misleading = new URL('https://example.org/abcdefghij1');
  misleading.username = 'youtu.be';
  for (const url of [
    'http://youtu.be/abcdefghij1',
    'javascript:alert(1)',
    'https://open.spotify.com.fake.org/album/123',
    misleading.href,
    'https://music.apple.com/us/album/test/../bad/../abc?i=x',
    'https://youtube.com/watch?v=bad',
  ])
    assert.throws(() => reference(url));
});
