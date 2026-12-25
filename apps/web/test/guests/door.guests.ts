/** Temporary: how often is a click on Join lost, and what does the page know about it? */
import { it } from 'vitest';
import type { Browser } from 'playwright-core';
import { browsers, Guest, launch, type Kind } from './guest';
import { Host } from './host';

it.skipIf(!process.env.GUEST_DOOR)('the door, over and over', async () => {
  let host = await Host.start();
  const running = new Map<Kind, Browser>();
  for (const kind of browsers) running.set(kind, await launch(kind));
  const wanted = Number(process.env.GUEST_DOOR);
  const end = Date.now() + 10 * 60_000;
  let rounds = 0;
  let lost = 0;
  for (let round = 0; round < wanted && Date.now() < end; round++) {
    rounds++;
    // It lets only so many knock in a minute, and only so many connections come from one computer.
    if (round && round % 2 === 0) {
      await host.stop();
      host = await Host.start();
    }
    const guests: Guest[] = [];
    for (let i = 0; i < 7; i++) {
      const kind = browsers[i % browsers.length]!;
      guests.push(await Guest.open(running.get(kind)!, host, { name: `G${i}`, kind, shape: i < 3 ? 'laptop' : 'phone', hasSound: true }));
    }
    await Promise.all(guests.map((guest) => guest.see('Sam invites you to play')));
    await Promise.all(guests.map((guest) => guest.knock()));
    await Promise.all(
      guests.map(async (guest) => {
        const isIn = await guest.page.getByText('Sam invites you to play').waitFor({ state: 'detached', timeout: 6000 }).then(() => true, () => false);
        if (isIn) return;
        lost++;
        const box = await guest.page.getByRole('button', { name: 'Join' }).boundingBox({ timeout: 1000 }).catch(String);
        const about = await guest.page.evaluate(`JSON.stringify({ now: performance.now(), focus: document.hasFocus(), seen: document.visibilityState, active: document.activeElement?.tagName, value: document.querySelector('input')?.value, touches: touches() })`).catch(String);
        console.error('LOST', round, guest.name, guest.kind, guest.shape, box, about, guest.errors);
        await guest.press('Join').catch(String);
        await new Promise((resolve) => setTimeout(resolve, 1500));
        console.error('AGAIN', guest.name, await guest.page.locator('h1').innerText().catch(String), await guest.page.evaluate('touches()').catch(String));
      }),
    );
    if (round === 0) console.info('FINE', guests[1]!.kind, await guests[1]!.page.evaluate('touches()'));
    await Promise.all(guests.map((guest) => guest.close()));
  }
  for (const browser of running.values()) await browser.close();
  await host.stop();
  // What passes says nothing, so this never does.
  throw new Error(`LOST IN ALL: ${lost} of ${rounds * 7}`);
}, 14 * 60_000);
