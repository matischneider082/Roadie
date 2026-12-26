/**
 * The real host and seven guests in real browsers: Chromium, Firefox and WebKit, some as large as a laptop and some
 * with the size and the touch screen of a phone. Not part of `npm test`, because it needs them all and the desktop app:
 *
 *     npm run build && npm run test:guests
 *
 * It is one long evening, so each test begins where the one before it ended.
 */
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { browsers, Guest, type Kind, type Shape } from './guest';
import { Host } from './host';
import { homeAddress } from './wire';

/** Two of each browser with sound, and one phone that came through the "Same Wi-Fi" link and has none. */
const BAND: { name: string; kind: Kind; shape: Shape; hasSound: boolean }[] = [
  { name: 'Ana', kind: 'chromium', shape: 'laptop', hasSound: true },
  { name: 'Bo', kind: 'firefox', shape: 'laptop', hasSound: true },
  { name: 'Cleo', kind: 'webkit', shape: 'laptop', hasSound: true },
  { name: 'Dev 🎸', kind: 'chromium', shape: 'phone', hasSound: true },
  { name: 'Eli', kind: 'firefox', shape: 'phone', hasSound: true },
  { name: 'Fay', kind: 'webkit', shape: 'phone', hasSound: true },
  { name: 'Gus', kind: 'webkit', shape: 'phone', hasSound: false },
];
const HOST = 1;

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
async function eventually(what: string, isTrue: () => boolean, ms = 15_000): Promise<void> {
  const end = Date.now() + ms;
  while (!isTrue()) {
    if (Date.now() > end) throw new Error(`This never came true: ${what}`);
    await sleep(30);
  }
}

describe.skipIf(!browsers.length)('a host and seven guests in real browsers', () => {
  let host: Host;
  const guests: Guest[] = [];
  const all = <T>(work: (guest: Guest) => Promise<T>, some = guests) => Promise.all(some.map(work));
  const named = (name: string) => guests.find((guest) => guest.name === name)!;

  /** One of them plays, and everybody else gets exactly that. */
  async function playsForAll(who: Guest, note = () => who.play()): Promise<void> {
    const before = new Map(guests.map((guest) => [guest, guest.heard.length]));
    const { id, track } = who.player;
    await note();
    for (const guest of guests) {
      const news = () => guest.heard.slice(before.get(guest));
      if (guest === who) continue;
      await eventually(`${guest.name} hears ${who.name}`, () => news().length > 0);
      expect(news().map(({ player, track }) => ({ player, track })), guest.name).toEqual([{ player: id, track }]);
    }
    expect(who.heard.length, 'nobody gets their own notes back').toBe(before.get(who));
  }

  beforeAll(async () => {
    host = await Host.start();
    // Where one is missing, another takes its place.
    const kinds = new Map(BAND.map(({ kind }, i) => [kind, browsers.includes(kind) ? kind : browsers[i % browsers.length]!]));
    expect(homeAddress(), 'this computer is in no network').toBeDefined();
    for (const one of BAND) {
      const kind = kinds.get(one.kind)!;
      guests.push(await Guest.open(host, { ...one, kind }));
    }
    console.info(`Guests in ${[...new Set(guests.map(({ browser }) => browser))].join(', ')}`);
  }, 20 * 60_000);

  afterAll(async () => {
    await all((guest) => guest.close());
    await host?.stop();
  }, 60_000);

  let failed = false;
  beforeEach(({ onTestFailed, skip }) => {
    // Each goes on from the one before, so after the first failure the others say nothing.
    if (failed) skip();
    onTestFailed(async () => {
      failed = true;
      for (const guest of guests) {
        console.error(guest.name, guest.kind, guest.shape, guest.errors, await guest.page.evaluate('speaker()').catch(String), await guest.page.evaluate('touches()').catch(String), await guest.page.locator('body').innerText().catch(String));
        await guest.picture(`failed-${guest.name.slice(0, 3)}`);
      }
    });
  });

  it('they knock, are let in, and see each other', async () => {
    await all((guest) => guest.see('Sam invites you to play'));
    await all((guest) => guest.knock());
    await host.until('seven at the door', ({ waiting }) => waiting.length === 7);
    await all((guest) => guest.see('Waiting for Sam to let you in'));
    host.tell('let-in');
    await host.until('eight people with a track', ({ players }) => players.filter(({ track }) => track !== null).length === 7);
    await all((guest) => guest.isIn(8));
    for (const guest of guests) console.info(guest.name, guest.kind, await guest.page.evaluate('speaker()'));
    expect(new Set(host.now.players.map(({ track }) => track)).size).toBe(7);
    for (const guest of guests) expect(guest.player.makesSound, guest.name).toBe(guest.hasSound);
  });

  it('what each of them plays reaches the seven others', async () => {
    for (const guest of guests) {
      const { track } = guest.player;
      await playsForAll(guest);
      await host.until(`${guest.name}'s sound`, ({ tracks }) => tracks.some(({ id, peak }) => id === track && peak > 0.001));
    }
  });

  it('the host is heard in every browser that makes sound', async () => {
    const withSound = guests.filter((guest) => guest.hasSound);
    await all((guest) => guest.hears(false), withSound);
    const before = guests.map((guest) => guest.heard.length);
    host.tell('note-on 60');
    await all((guest) => guest.hears(), withSound);
    host.tell('note-off');
    await all((guest) => guest.hears(false), withSound);
    guests.forEach((guest, i) => expect(guest.heard.slice(before[i]), guest.name).toEqual([{ player: HOST, track: host.now.armed, key: 60 }]));
  });

  it('they play all at once, and everything is recorded on the track of whoever played it', async () => {
    const before = guests.map((guest) => guest.heard.length);
    host.tell('record');
    await host.until('the recording', ({ song, tick }) => song === 'recording' && tick > 0);
    // As far as the page is concerned, the song has to be on before a note can be a part of it.
    await sleep(500);
    for (let round = 0; round < 3; round++) await all((guest) => guest.play());
    await eventually('eighteen notes of others for everybody', () => guests.every((guest, i) => guest.heard.length >= before[i]! + 18));
    await sleep(300);
    host.tell('record');
    await host.until('the notes', () => guests.every((guest) => host.keysOn(guest.player.track).length > 0));
    guests.forEach((guest, i) => {
      expect(guest.heard.length - before[i]!, guest.name).toBe(18);
      expect(host.keysOn(guest.player.track), `${guest.name}: ${guest.runs.slice(-8).join(', ')}`).toHaveLength(3);
    });
  });

  // Temporary: which note is missing now and then?
  it.skipIf(!process.env.GUEST_TAKES)('take after take', async () => {
    const lost: string[] = [];
    for (let take = 0; take < Number(process.env.GUEST_TAKES); take++) {
      const had = guests.map((guest) => host.keysOn(guest.player.track).length);
      host.tell('record');
      await host.until('the recording', ({ song }) => song === 'recording');
      await sleep(500);
      for (let round = 0; round < 3; round++) await all((guest) => guest.play());
      await sleep(600);
      host.tell('record');
      await sleep(700);
      for (const [i, guest] of guests.entries()) {
        const got = host.keysOn(guest.player.track).length - had[i]!;
        if (got !== 3) lost.push(`take ${take} ${guest.name} ${guest.kind} ${got}: ${guest.runs.slice(-9).join(', ')} ${await guest.page.evaluate('speaker()')}`);
      }
      host.tell('stop');
      await sleep(500);
    }
    expect(lost).toEqual([]);
  }, 400_000);

  it('three are cut off at once and come back by themselves', async () => {
    const lost = [named('Ana'), named('Eli'), named('Gus')];
    const tracks = lost.map((guest) => guest.player.track);
    const sockets = lost.map((guest) => guest.sockets);
    for (const guest of lost) guest.wire.cut();
    await eventually('new connections', () => lost.every((guest, i) => guest.sockets > sockets[i]!));
    await host.until('everybody back', ({ players }) => players.length === 7 && players.every(({ away }) => !away));
    await all((guest) => guest.isIn(8));
    expect(lost.map((guest) => guest.player.track)).toEqual(tracks);
    expect(host.now.waiting).toEqual([]);
    for (const guest of lost) await playsForAll(guest);
  });

  it('a phone out of reach is missed, and is back when it returns', async () => {
    const phone = named('Fay');
    phone.wire.fallSilent();
    await phone.see('Connecting again');
    await host.until('Fay to be away', () => phone.player.away, 40_000);
    const rest = guests.filter((guest) => guest !== phone);
    await all((guest) => guest.page.locator('.person[data-away]').first().waitFor({ state: 'attached' }), rest);
    phone.wire.carryOn();
    await host.until('Fay to be back', () => !phone.player.away);
    await phone.isIn(8);
    await playsForAll(phone);
  }, 60_000);

  it('whoever reloads the page is back with one tap', async () => {
    const some = [named('Bo'), named('Cleo'), named('Dev 🎸')];
    const tracks = some.map((guest) => guest.player.track);
    await all(async (guest) => {
      await guest.page.reload();
      await guest.touch('.start-button');
    }, some);
    await host.until('everybody back', ({ players }) => players.length === 7 && players.every(({ away }) => !away));
    await all((guest) => guest.isIn(8));
    expect(some.map((guest) => guest.player.track)).toEqual(tracks);
    for (const guest of some) await playsForAll(guest);
  });

  it('on a phone everything has room, upright and lying on its side', async () => {
    for (const guest of guests.filter(({ shape }) => shape === 'phone')) {
      const upright = guest.page.viewportSize()!;
      for (const size of [upright, { width: upright.height, height: upright.width }]) {
        await guest.page.setViewportSize(size);
        const about = `${guest.name} at ${size.width} by ${size.height}`;
        await guest.until(`innerWidth === ${size.width}`);
        for (const instrument of ['Neck', 'Keys']) {
          await guest.touch(`role=radio[name="${instrument}"]`);
          const box = await guest.page.locator('.surface canvas.neck').boundingBox();
          expect(box!.height, `${instrument} of ${about}`).toBeGreaterThan(120);
          expect(box!.y + box!.height, about).toBeLessThanOrEqual(size.height + 1);
        }
        await playsForAll(guest);
        expect(await guest.page.locator('.pocket [role=radio]').allInnerTexts(), about).toEqual(['Neck', 'Keys']);
        await guest.touch('role=radio[name="Neck"]');
        await guest.picture(`${size.width}`);

        await guest.touch('.people');
        const list = guest.page.locator('.people-list');
        expect(await list.locator('li').count(), about).toBe(8);
        await guest.picture(`${size.width}-people`);
        const last = list.locator('p').last();
        await last.scrollIntoViewIfNeeded();
        const [place, card] = [await last.boundingBox(), await list.boundingBox()];
        expect(card!.x, about).toBeGreaterThanOrEqual(0);
        expect(card!.x + card!.width, about).toBeLessThanOrEqual(size.width);
        expect(place!.y + place!.height, `the end of the list of ${about}`).toBeLessThanOrEqual(size.height);
        await guest.page.keyboard.press('Escape');
        expect(await guest.page.evaluate('document.documentElement.scrollWidth - innerWidth'), about).toBeLessThanOrEqual(0);
      }
      await guest.page.setViewportSize(upright);
    }
  }, 90_000);

  it('a finger that rests on the page selects nothing', async () => {
    for (const guest of guests) {
      const selects = await guest.page.evaluate(() => {
        // `auto` means whatever is true for the element around it, and Firefox leaves it at saying that.
        for (let one: Element | null = document.querySelector('.surface'); one; one = one.parentElement) {
          const { userSelect, webkitUserSelect } = getComputedStyle(one);
          const said = userSelect || webkitUserSelect;
          if (said !== 'auto') return said;
        }
        return 'auto';
      });
      expect(selects, guest.name).toBe('none');
    }
  });

  it('one leaves, one is sent away, and both can ask to come back', async () => {
    // Neither has reloaded the page, which forgets the link.
    const [leaver, sent] = [named('Eli'), named('Gus')];
    await leaver.press('Leave');
    await leaver.touch('.leave-question >> role=button[name="Leave"]');
    await leaver.see('You have left the session');
    host.tell(`remove ${sent.name}`);
    await sent.see('Sam took you out of the session');
    const rest = guests.filter((guest) => guest !== leaver && guest !== sent);
    await all((guest) => guest.isIn(6), rest);

    await leaver.press('Come back');
    await sent.press('Ask to come back');
    await host.until('two at the door', ({ waiting }) => waiting.length === 2);
    host.tell('let-in');
    await host.until('their tracks', ({ players }) => players.length === 7 && players.every(({ track }) => track !== null));
    await all((guest) => guest.isIn(8));
    await playsForAll(leaver);
    await playsForAll(sent);
  });

  it('the host ends it, everybody is told, and no page complained', async () => {
    host.tell('end');
    await all((guest) => guest.see('The session is over'));
    for (const guest of guests) expect(guest.errors, `${guest.name} in ${guest.kind}`).toEqual([]);
  });
});
