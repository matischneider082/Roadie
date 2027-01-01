/**
 * The Create view as somebody meets it: what it says, what it asks first, and what can be seen and reached in a small
 * window, on a tablet and with the keyboard alone. Writing a song and playing it is in `app.look.ts`.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const DESKTOP: Size = [1536, 864];
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const NARROW: Size = [320, 640];
const TABLET: Size = [820, 1180];
const TABLET_WIDE: Size = [1024, 768];
/** What is left of a phone's window over its keyboard. */
const OVER_KEYS: Size = [390, 480];
/** Where the songs stand under the form. */
const NARROW_ONES: [string, Size][] = [['a phone', PHONE], ['a phone on its side', LANDSCAPE], ['a narrow phone', NARROW], ['a tablet', TABLET]];

const HELP = `
  /** All of it can be seen: it is in the part of the window that the view has, and nothing lies over its middle. */
  window.inSight = (e) => {
    if (!e?.getClientRects().length) return false;
    const view = document.querySelector('.view-main').getBoundingClientRect();
    const { top, bottom, left, right } = e.getBoundingClientRect();
    if (top < view.top - 1 || bottom > view.bottom + 1 || left < view.left - 1 || right > view.right + 1) return false;
    const over = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
    return e.contains(over) || Boolean(over?.contains(e));
  };
  window.named = (words) => [...document.querySelectorAll('.create button')]
    .filter((one) => one.getClientRects().length && [one.ariaLabel, one.innerText.trim()].includes(words));
`;

describe.skipIf(!browserPath)('Create', () => {
  let look: Look;
  let page: Page;
  beforeAll(async () => {
    look = await Look.start();
  }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    const errors = page?.errors ?? [];
    await page?.close();
    expect(errors).toEqual([]);
  });

  const goThere = async () => {
    if (await page.has('.second-row [data-value=create]')) await page.tap('.second-row [data-value=create]');
    else {
      await page.tap('.mobile-more-button');
      await page.until('document.querySelector(".mobile-views")');
      await page.evaluate(`[...document.querySelectorAll('.mobile-views button')].find((one) => one.textContent.trim() === 'Create').click()`);
    }
    await page.until('document.querySelector(".create-words")');
    await page.rest();
  };
  const arrive = async (size: Size = DESKTOP, query = '') => {
    page = await look.home({ size, query });
    await page.evaluate(HELP);
    await goThere();
  };
  const dispatch = (action: object) => page.evaluate(`studio.dispatch(${JSON.stringify(action)})`).then(page.rest);
  const says = (words: string) => page.until(`document.querySelector('.create').innerText.includes(${JSON.stringify(words)})`, 8000);
  const inSight = (selector: string) => page.evaluate<boolean>(`inSight(document.querySelector(${JSON.stringify(selector)}))`);
  const isOffered = (words: string) => page.evaluate<boolean>(`named(${JSON.stringify(words)}).some(inSight)`);
  /** Scrolls only as somebody would: to what is not to be seen yet. */
  const bring = async (selector: string) => {
    if (await inSight(selector)) return;
    await page.evaluate(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: 'center' })`);
    await page.rest();
  };
  /** One finger, from the middle of something. */
  const swipe = async (selector: string, right: number, down: number) => {
    const [x, y] = await page.evaluate<[number, number]>(`(() => {
      const box = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return [box.x + box.width / 2, box.y + box.height / 2];
    })()`);
    const touch = (type: string, touchPoints: object[]) => page.send('Input.dispatchTouchEvent', { type, touchPoints });
    await touch('touchStart', [{ x, y }]);
    for (let step = 0.1; step < 1.05; step += 0.1) await touch('touchMove', [{ x: x + right * step, y: y + down * step }]);
    await touch('touchEnd', []);
    await page.rest();
  };
  const showForm = async (form: string) => {
    await bring('.create-head [role=radiogroup]');
    await page.press(form);
  };
  const field = () => page.evaluate<string>('document.querySelector(".create-words").value');
  /** Other words in the field. */
  const describeAs = async (words: string) => {
    await page.evaluate('void document.querySelector(".create-words").focus(), document.querySelector(".create-words").select()');
    await page.type(words);
  };
  const isPlaying = () => page.until('studio.status.state === "playing" && studio.status.tick > 0');
  const make = async (words: string) => {
    await describeAs(words);
    await bring('.create-go');
    await page.tap('.create-go');
    await page.until(`studio.view.project.name === ${JSON.stringify(words)}`);
    await isPlaying();
    await page.rest();
  };
  const stop = async () => {
    if (await page.evaluate('studio.status.state !== "stopped"')) await dispatch({ type: 'playStop' });
    await page.until('studio.status.state === "stopped"');
    await page.rest();
  };
  const press = async (key: string, code: string, windowsVirtualKeyCode: number, modifiers = 0) => {
    const event = { key, code, windowsVirtualKeyCode, modifiers };
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  const tab = () => press('Tab', 'Tab', 9);
  const CTRL = 2;
  /** What has the focus, in words. */
  const focused = () =>
    page.evaluate<string>('document.activeElement === document.body ? "nothing" : (document.activeElement.ariaLabel || document.activeElement.innerText || document.activeElement.id).trim()');
  /** The answers wait for a moment, so that a double tap is none. */
  const readTheQuestion = () => page.evaluate('new Promise((done) => setTimeout(done, 600))');
  /** Two songs in the list, and a third that is open. */
  const threeSongs = async () => {
    for (const words of ['House', 'Slow jazz', 'Slow blues in E']) await make(words);
    await stop();
    await page.until('document.querySelectorAll(".create-others button").length >= 2');
  };

  // ---------------------------------------------------------------- nothing is lost without a word

  it.each([['a computer', DESKTOP], ['a phone', PHONE]] as [string, Size][])('keeps the take when another song is tapped, and says why none opens, on %s', async (_, size) => {
    await arrive(size, '?guitar=jamstik');
    await threeSongs();
    const off = `[document.querySelector('.create-go').disabled, [...document.querySelectorAll('.create-others button')].every((row) => row.disabled),
      named('Another take').every((one) => one.disabled)]`;
    expect(await page.evaluate(off)).toEqual([false, false, false]);
    const notes = 'studio.view.project.tracks.flatMap(({ regions }) => regions.flatMap(({ notes }) => notes)).length';
    const before = await page.evaluate<number>(notes);

    await dispatch({ type: 'toggleRecord' });
    await page.until('studio.status.state === "countIn"');
    await page.rest();
    expect(await page.evaluate(off), 'while it counts in').toEqual([true, true, true]);
    await page.until('studio.view.recording !== null');
    for (const fret of [0, 2, 3]) await page.evaluate(`void guitar.pluck(1, ${fret}, 90, 200), new Promise((done) => setTimeout(done, 400))`);
    await bring('.create-others button');
    expect(await page.evaluate(off), 'while it records').toEqual([true, true, true]);
    await says('Stop recording first. Opening another song closes this one.');
    await page.tap('.create-others button');
    expect(await page.evaluate('[studio.view.project.name, studio.view.recording !== null]')).toEqual(['Slow blues in E', true]);

    await stop();
    expect(await page.evaluate<number>(notes)).toBeGreaterThan(before);
    expect((await page.evaluate<unknown[]>(off))[1]).toBe(false);
    expect(await page.text('.create')).not.toContain('Stop recording first');
  }, 90_000);

  it('asks before it opens another song, in the words of Create, and hands the keyboard on', async () => {
    await arrive();
    await threeSongs();
    await dispatch({ type: 'setTempo', bpm: 77 });
    await tab();
    const focusRow = () => page.evaluate('document.querySelector(".create-others button").focus()');
    await focusRow();
    const row = await focused();
    expect(row).toMatch(/^Open and play /);
    await page.key('Enter');
    await says('Close Slow blues in E? It stays under Your songs, but its undo steps are lost.');
    expect(await focused()).toBe('Keep it open');
    await page.key('Escape');
    expect(await page.text('.create')).not.toContain('undo steps are lost');
    expect(await focused()).toBe(row);
    expect(await page.evaluate('[studio.view.project.tempo, studio.view.canUndo, studio.status.state]')).toEqual([77, true, 'stopped']);

    await page.key('Enter');
    await readTheQuestion();
    await page.key('Enter');
    expect(await focused(), 'after Keep it open').toBe(row);
    expect(await page.evaluate('studio.view.project.tempo')).toBe(77);

    await page.key('Enter');
    await readTheQuestion();
    await tab();
    expect(await focused()).toBe('Open anyway');
    await page.key('Enter');
    await isPlaying();
    const name = await page.evaluate<string>('studio.view.project.name');
    expect(row).toBe(`Open and play ${name}`);
    await page.until(`document.activeElement.ariaLabel === 'Stop ${name}'`, 4000);

    // With nothing to lose there is nothing to ask.
    await stop();
    await page.tap('.create-others button');
    await page.until(`studio.view.project.name !== ${JSON.stringify(name)}`, 4000);
    expect(await page.text('.create')).not.toContain('undo steps are lost');
  }, 90_000);

  it('goes back to Create after its question, and does not tell old news', async () => {
    await arrive();
    await make('House');
    expect(await page.text('.create-news')).toContain('House is ready');
    await stop();
    await dispatch({ type: 'setTempo', bpm: 77 });
    await tab();
    for (const no of ['Escape', 'Enter']) {
      await page.evaluate('document.querySelector(".create-go").focus()');
      await page.key('Enter');
      expect(await focused()).toBe('Keep it open');
      await readTheQuestion();
      await page.key(no);
      expect(await page.text('.create')).not.toContain('undo steps are lost');
      expect(await page.evaluate('document.activeElement.className')).toContain('create-go');
      expect(await page.text('.create-news')).toBe('');
    }
    await page.key('Enter');
    await readTheQuestion();
    await page.press('Create anyway');
    await page.until('studio.view.project.name === "House, take 2"');
    await isPlaying();
    expect(await page.evaluate('document.activeElement.className')).toContain('create-go');
    expect(await page.text('.create-news')).toContain('House, take 2 is ready');
    await describeAs('House, soft');
    expect(await page.text('.create-news'), 'with other words').toBe('');
    await describeAs('House');
    expect(await page.text('.create-news'), 'with the old ones again').toBe('');

    // A take ends the question too.
    await stop();
    await dispatch({ type: 'setTempo', bpm: 78 });
    await page.tap('.create-go');
    await says('undo steps are lost');
    await dispatch({ type: 'toggleRecord' });
    expect(await page.text('.create')).not.toContain('undo steps are lost');
    await stop();
    expect(await page.text('.create'), 'after the take').not.toContain('undo steps are lost');

    // The line speaks of the song that is open, or not at all.
    await page.until('document.querySelector(".create-others button")');
    await page.tap('.create-others button');
    await readTheQuestion();
    await page.press('Open anyway');
    await page.until('studio.view.project.tempo === 77', 4000);
    await page.rest();
    expect(await page.text('.create-news')).toBe('');
  }, 90_000);

  it.each([['Simple', DESKTOP], ['Advanced', DESKTOP], ['Simple', PHONE], ['Advanced', PHONE]] as [string, Size][])(
    'takes a double tap for one, in %s at %i wide', async (form, size) => {
      await arrive(size);
      await make('House');
      await stop();
      await dispatch({ type: 'setTempo', bpm: 77 });
      await showForm(form);
      await bring('.create-go');
      const at = await page.evaluate<{ x: number; y: number }>(`(() => {
        const { left, right, top, bottom } = document.querySelector('.create-go').getBoundingClientRect();
        return { x: right - 60, y: (top + bottom) / 2 };
      })()`);
      const mouse = (type: string, buttons: number, clickCount: number) =>
        page.send('Input.dispatchMouseEvent', { type, buttons, clickCount, button: 'left', ...at });
      for (const count of [1, 2]) {
        await mouse('mousePressed', 1, count);
        await mouse('mouseReleased', 0, count);
        await page.rest();
      }
      await says('undo steps are lost');
      expect(await isOffered('Keep it open')).toBe(true);
      expect(await isOffered('Create anyway')).toBe(true);
      expect(await page.evaluate('studio.view.project.tempo')).toBe(77);
    }, 60_000);

  it('makes other notes of the same words when Create is tapped once more', async () => {
    await arrive();
    const notes = () => page.evaluate<string>('JSON.stringify(studio.view.project.tracks.map(({ regions }) => regions.map(({ notes }) => notes)))');
    await make('House');
    await stop();
    const first = await notes();
    await page.tap('.create-go');
    await says('House, take 2 is ready');
    expect(await notes()).not.toBe(first);
    await stop();
    await page.tap('.create-go');
    await says('House, take 3 is ready');
  }, 40_000);

  it.each([['a computer', DESKTOP], ['a phone', PHONE], ['a narrow phone', NARROW]] as [string, Size][])('gives the words back that an idea took the place of, on %s', async (_, size) => {
    await arrive(size);
    const mine = 'Something slow for my sister, with a flute';
    await describeAs(mine);
    const take = async (at: number) => {
      await bring(`.create-ideas li:nth-child(${at}) button`);
      await page.tap(`.create-ideas li:nth-child(${at}) button`);
    };
    await take(2);
    expect(await field()).not.toBe(mine);
    expect(await inSight('.create-words'), 'the field that changed').toBe(true);
    // Another idea does not push the words out.
    await take(3);
    expect(await isOffered('Put my words back')).toBe(true);
    await page.press('Put my words back');
    expect(await field()).toBe(mine);
    expect(await page.text('.create')).not.toContain('Put my words back');

    await take(1);
    await page.evaluate('document.querySelector(".create-words").focus()');
    await press('z', 'KeyZ', 90, CTRL);
    expect(await field(), 'after Ctrl+Z').toBe(mine);
  }, 60_000);

  // ---------------------------------------------------------------- words and choices

  it('says what a mood did, and names no style that nobody asked for', async () => {
    await arrive();
    for (const [words, answer] of [
      ['sad', ['Sad, so in a minor key']],
      ['a gloomy tune', ['Gloomy, so in a minor key']],
      ['happy', ['Happy, so in a major key']],
      ['sad pop', ['Pop', 'Sad, so in a minor key']],
    ] as const) {
      await describeAs(words);
      expect(await page.evaluate('[...document.querySelectorAll(".create-heard ul:first-of-type li")].map((one) => one.innerText.trim())'), words).toEqual(answer);
    }
    await describeAs('qwerty');
    expect(await page.text('.create-heard')).toContain('None of these words tell Roadie anything yet');
  }, 40_000);

  it('says only one thing about words that name what Roadie does not have', async () => {
    await arrive();
    for (const [words, answer] of [
      ['banjo', 'Roadie has no banjo yet, so another instrument plays.'],
      ['a waltz', 'Roadie writes songs in 4/4 only so far: four beats to the bar.'],
    ] as const) {
      await describeAs(words);
      expect(await page.text('.create-heard'), words).toBe(answer);
    }
  }, 40_000);

  it('makes the example that an empty field shows', async () => {
    await arrive();
    const example = await page.evaluate<string>('document.querySelector(".create-words").placeholder');
    await page.tap('.create-go');
    await isPlaying();
    expect(await field()).toBe(example);
    expect(await page.evaluate('studio.view.project.name')).toBe('Lo-fi for a rainy night with electric piano');
  }, 40_000);

  it('counts what was chosen in Advanced, says so in Simple, and lets go of it only when asked', async () => {
    await arrive();
    await describeAs('Slow blues in E');
    await page.press('Advanced');
    await page.press('Reggae');
    await page.evaluate(`(() => {
      const range = document.querySelector('#create-tempo');
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(range, '112');
      range.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    const box = (name: string) => `[...document.querySelectorAll('.create-players label')].find((one) => one.innerText.trim() === '${name}').querySelector('input')`;
    if (await page.evaluate(`${box('Lead')}.checked`)) await page.evaluate(`${box('Lead')}.click()`);
    // Another style takes nothing of it back.
    await page.press('Jazz ballad');
    await page.press('Reggae');
    expect(await page.evaluate(`[document.querySelector('#create-tempo').value, ${box('Lead')}.checked]`)).toEqual(['112', false]);

    await page.press('Simple');
    await says('Chosen in Advanced');
    await describeAs('Slow blues in E, soft');
    const all = await page.text('.create-main');
    for (const choice of ['Reggae', '112 bpm', 'No lead']) expect(all, choice).toContain(choice);
    await page.tap('.create-go');
    await isPlaying();
    expect(await page.evaluate('[studio.view.project.tempo, studio.view.project.tracks.some(({ patch }) => patch.category === "leads")]')).toEqual([112, false]);

    await page.press('Drop my choices');
    expect(await page.text('.create-main')).not.toContain('112 bpm');
    await page.press('Advanced');
    expect(await page.text('.create-chips [aria-checked=true]')).toBe('Blues');
  }, 60_000);

  it('Advanced puts sounds in groups, steps the tempo, and says what cannot be chosen', async () => {
    await arrive();
    await page.press('Advanced');
    const groups = (part: string) => page.evaluate(`[...document.querySelectorAll('select[aria-label="Sound of the ${part}"] optgroup')].map(({ label }) => label)`);
    expect(await groups('chords')).toEqual(['Keys', 'Organ', 'Guitar']);
    expect(await groups('lead')).toEqual(['Leads', 'Guitar', 'Keys']);
    expect(await page.evaluate('[...document.querySelectorAll("#create-key option")].map((one) => one.innerText).filter((name) => /[#b]/.test(name))'))
      .toEqual(['C# / Db', 'D# / Eb', 'F# / Gb', 'G# / Ab', 'A# / Bb']);

    const tempo = () => page.evaluate<number>('Number(document.querySelector("#create-tempo").value)');
    const before = await tempo();
    await page.press('Tempo: more');
    await page.press('Tempo: more');
    await page.press('Tempo: less');
    expect(await tempo()).toBe(before + 1);

    expect(await page.text('.create-players')).toContain('The kit of the style');
    expect(await page.text('.create-fields')).not.toContain('One has to play');
    for (;;) {
      const next = await page.evaluate<number>('[...document.querySelectorAll(".create-players input:checked")].length');
      if (next === 1) break;
      await page.evaluate('document.querySelector(".create-players input:checked").click()');
      await page.rest();
    }
    expect(await page.evaluate('document.querySelector(".create-players input:checked").disabled')).toBe(true);
    await says('One has to play');
  }, 40_000);

  it('names in Advanced who plays what the words asked for, also an organ that has the tune', async () => {
    await arrive();
    await describeAs('Pop with organ and piano');
    await showForm('Advanced');
    const lead = 'select[aria-label="Sound of the lead"]';
    const plays = () => page.evaluate<string>(`document.querySelector('${lead}').selectedOptions[0].innerText.trim()`);
    const groups = () => page.evaluate(`[...document.querySelectorAll('${lead} optgroup')].map(({ label }) => label)`);
    expect([await plays(), await groups()]).toEqual(['Slow Burn Organ', ['Leads', 'Guitar', 'Keys', 'Organ']]);
    // Another one was tapped by mistake, and the organ is still there.
    await page.evaluate(`{
      const list = document.querySelector('${lead}');
      list.value = 'mellow-lead';
      list.dispatchEvent(new Event('change', { bubbles: true }));
    }`).then(page.rest);
    expect([await plays(), await groups()]).toEqual(['Mellow Lead', ['Leads', 'Guitar', 'Keys', 'Organ']]);
  }, 40_000);

  it('leaves the tempo alone when a finger on it only scrolls, and follows one that slides', async () => {
    await arrive(PHONE);
    await showForm('Advanced');
    const tempo = () => page.evaluate<number>('Number(document.querySelector("#create-tempo").value)');
    const scrolled = () => page.evaluate<number>('document.querySelector(".create").scrollTop');
    const before = await tempo();
    for (const start of ['#create-tempo', '[aria-label="Tempo: less"]']) {
      await page.evaluate(`document.querySelector('.create-pair').scrollIntoView({ block: 'center' })`);
      await page.rest();
      const top = await scrolled();
      await swipe(start, 0, -120);
      expect(await scrolled(), start).toBeGreaterThan(top + 60);
      expect(await tempo(), start).toBe(before);
    }
    expect(await page.text('.create-fields')).not.toContain('Drop my choices');

    await swipe('#create-tempo', 60, 0);
    expect(await tempo()).toBeGreaterThan(before);
    expect(await page.text('.create-fields')).toContain('Drop my choices');
  }, 40_000);

  it('says how much it reads before the field stops', async () => {
    await arrive(PHONE);
    await describeAs('Slow blues in E. '.repeat(12));
    expect(await page.text('.create-main')).not.toContain('letters');
    await describeAs('Slow blues in E. '.repeat(22));
    await says('374 of 400 letters');
    await describeAs('Slow blues in E. '.repeat(30));
    expect((await field()).length).toBe(400);
    await says('Anything after them is left out');
  }, 40_000);

  // ---------------------------------------------------------------- in sight and in reach

  it.each(NARROW_ONES)('says beside the button what was made, what to do with it, and why it is off, on %s', async (_, size) => {
    await arrive(size, '?guitar=jamstik');
    await describeAs('Slow jazz ballad with saxophone, no drums');
    await page.evaluate('document.activeElement.blur()');
    await page.tap('.create-go');
    await isPlaying();
    await page.rest();
    expect(await page.text('.create-news')).toContain('is ready: 4 tracks at 60 bpm');
    expect(await inSight('.create-news')).toBe(true);
    expect(await inSight('.create-go')).toBe(true);
    expect(await isOffered('Another take')).toBe(true);
    expect(await isOffered('Edit the tracks')).toBe(true);

    await stop();
    await dispatch({ type: 'toggleRecord' });
    await page.until('studio.view.recording !== null');
    await page.rest();
    expect(await page.text('.create-news')).toContain('Stop recording first');
    expect(await inSight('.create-news')).toBe(true);
    await stop();
    await dispatch({ type: 'undo' });
    await page.press('Edit the tracks');
    await page.until('document.querySelector(".arrange")', 8000);
  }, 90_000);

  it.each([['a phone', PHONE], ['a phone on its side', LANDSCAPE], ['a narrow phone', NARROW], ['a phone with its keyboard open', OVER_KEYS]] as [string, Size][])(
    'has the field, what it understood and the button in one window, on %s', async (_, size) => {
      await arrive(size);
      if (size !== OVER_KEYS) expect(await page.evaluate(`[...document.querySelectorAll('.create-main p')].some((one) => one.innerText.includes('cannot sing') && inSight(one))`)).toBe(true);
      await describeAs('Slow jazz ballad with saxophone, no drums');
      await page.rest();
      expect(await inSight('.create-words')).toBe(true);
      expect(await inSight('.create-heard')).toBe(true);
      expect(await inSight('.create-go')).toBe(true);
    }, 40_000);

  it.each([['large', DESKTOP], ['small', [1180, 720]], ['wide tablet', TABLET_WIDE], ['phone', PHONE], ['landscape', LANDSCAPE], ['narrow', NARROW], ['twice as large', [768, 432]]] as [string, Size][])(
    'hides nothing behind the button from the Tab key, on the %s screen', async (_, size) => {
      await arrive(size);
      for (const form of ['Simple', 'Advanced']) {
        await showForm(form);
        await page.evaluate(`document.querySelector('.create-head [aria-checked=true]').focus()`);
        const hidden: string[] = [];
        for (let i = 0; i < 30; i++) {
          await tab();
          const [isInForm, isSeen] = await page.evaluate<[boolean, boolean]>(`(() => {
            const at = document.activeElement;
            // A field that is higher than the window cannot be seen as a whole, but its edge can.
            const target = at.matches('.create-players input') ? at.closest('label') : at;
            return [Boolean(at.closest('.create-main')), inSight(target)];
          })()`);
          if (!isInForm) break;
          if (!isSeen) hidden.push(await focused());
        }
        expect(hidden, form).toEqual([]);
        expect(await page.evaluate(`[...document.querySelectorAll('.create, .create-main, .create-songs')].filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.className)`), `${form} is too wide`).toEqual([]);
        expect(await page.evaluate(`(() => {
          const [form, songs] = ['.create-main form', '.create-songs > .create-head'].map((one) => document.querySelector(one).getBoundingClientRect());
          return songs.top < form.bottom || [form.left - songs.left, form.right - songs.right].every((far) => Math.abs(far) < 1);
        })()`), `${form}: the songs under it have its edges`).toBe(true);
      }
      expect(await page.evaluate(`[...document.querySelectorAll('.create-players select')].flatMap((list) => {
        const whole = list.cloneNode(false);
        whole.append(new Option(list.options[0].text));
        whole.style.width = 'max-content';
        const has = list.getBoundingClientRect().width;
        list.replaceWith(whole);
        const wants = whole.getBoundingClientRect().width;
        whole.replaceWith(list);
        // The bar of this browser takes room. On a phone it lies over the page.
        const { offsetWidth, clientWidth } = list.closest('.create');
        return wants > has + offsetWidth - clientWidth ? [list.ariaLabel + ' has ' + has + ' px for ' + wants] : [];
      })`), 'words that are cut').toEqual([]);
      // The fields end over the button and do not look out under it.
      await page.evaluate('for (const one of document.querySelectorAll(".create, .create-main")) one.scrollTop = 0');
      await page.rest();
      if (size[1] >= 560) {
        expect(await page.evaluate(`(() => {
          const view = document.querySelector('.view-main').getBoundingClientRect();
          const { left, right } = document.querySelector('.create-go').getBoundingClientRect();
          return [2, 20].map((up) => Boolean(document.elementFromPoint((left + right) / 2, view.bottom - up).closest('.create-finish')));
        })()`)).toEqual([true, true]);
      }
    }, 60_000);

  it.each([['large', DESKTOP], ['tablet', TABLET], ['wide tablet', TABLET_WIDE], ['low', [800, 560]]] as [string, Size][])('names every way to go, each with a drawing of its own, on the %s screen', async (_, size) => {
    await arrive(size);
    const ways = await page.evaluate<{ name: string; size: number; isWhole: boolean; tall: number; drawing: string }[]>(`[...document.querySelectorAll('.create-nav button')].map((way) => {
      const word = way.querySelector('span:last-of-type');
      return {
        name: word.getClientRects().length ? word.innerText.replace(/\\s+/g, ' ').trim() : '',
        size: parseFloat(getComputedStyle(word).fontSize),
        isWhole: word.scrollWidth <= word.clientWidth + 1 || getComputedStyle(word).display === 'inline',
        tall: way.getBoundingClientRect().height,
        drawing: way.querySelector('svg').innerHTML,
      };
    })`);
    expect(ways.map(({ name }) => name)).toEqual(['Create', 'Play', 'Arrange', 'Mix', 'Showroom', 'Tuner', 'Songs and files', 'Ask Roadie', 'Session']);
    expect(ways.filter(({ size: px, isWhole, tall }) => px < 15 || !isWhole || tall < 48)).toEqual([]);
    expect(new Set(ways.map(({ drawing }) => drawing)).size).toBe(ways.length);
    // All of them without scrolling, and none is cut.
    expect(await page.evaluate(`(() => { const nav = document.querySelector('.create-nav'); return [nav.scrollHeight <= nav.clientHeight, nav.scrollWidth <= nav.clientWidth]; })()`)).toEqual([true, true]);
  }, 40_000);

  it('does not lose the keyboard on the way in', async () => {
    page = await look.home();
    await page.evaluate(HELP);
    await tab();
    await page.evaluate('document.querySelector(".second-row [data-value=play]").focus()');
    await press('ArrowLeft', 'ArrowLeft', 37);
    await page.key('Enter');
    await page.until('document.querySelector(".create-words")');
    await page.rest();
    expect(await page.evaluate('Boolean(document.activeElement.closest(".create, .create-nav"))')).toBe(true);

    // Whoever came with the mouse has not asked to type.
    await page.tap('.create-nav [title=Mix]');
    await page.until('document.querySelector(".second-row")');
    await goThere();
    expect(await page.evaluate('document.activeElement.matches("textarea, input")')).toBe(false);
  }, 40_000);

  it.each([['Simple', DESKTOP], ['Simple', TABLET], ['Advanced', TABLET]] as [string, Size][])(
    'makes one take after the other with the same key, and tells them apart, in %s at %i wide', async (form, size) => {
      await arrive(size);
      const name = 'Dreamy ambient with flute and a long slow piano';
      await make(name);
      await showForm(form);
      await tab();
      await page.evaluate(`void named('Another take')[0].focus()`);
      for (const take of [2, 3]) {
        await page.key('Enter');
        await says(`${name}, take ${take} is ready`);
        expect(await focused()).toBe('Another take');
      }
      await page.until('document.querySelectorAll(".create-others button").length === 2');
      expect(await page.evaluate(`[...document.querySelectorAll('.create-song :is(h3, b)')].filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.innerText)`), 'cut names').toEqual([]);
    }, 40_000);

  it('makes a song with Ctrl and Enter from any field, and says so on the button', async () => {
    await arrive();
    expect(await page.text('.create-go')).toBe('Create Ctrl + Enter');
    await page.press('Advanced');
    await page.evaluate('void document.querySelector("#create-name").focus(), document.querySelector("#create-name").select()');
    await page.type('Mine alone');
    await press('Enter', 'Enter', 13, CTRL);
    await page.until('studio.view.project.name === "Mine alone"', 8000);
    await isPlaying();
    // Not while something is recorded, whatever the button shows.
    await stop();
    await page.evaluate('void document.querySelector("#create-name").select()');
    await page.type('Another one');
    await dispatch({ type: 'toggleRecord' });
    await press('Enter', 'Enter', 13, CTRL);
    expect(await page.evaluate('studio.view.project.name')).toBe('Mine alone');
    await stop();

    // After the question the keyboard is where it was.
    await dispatch({ type: 'setTempo', bpm: 77 });
    await press('Enter', 'Enter', 13, CTRL);
    expect(await focused()).toBe('Keep it open');
    await page.key('Escape');
    expect(await page.evaluate('document.activeElement.id')).toBe('create-name');
  }, 60_000);

  // ---------------------------------------------------------------- the list of songs

  it('looks for the songs again when they could not be read', async () => {
    page = await look.home();
    await page.evaluate(HELP);
    await page.evaluate(`(() => {
      const real = studio.listSaved.bind(studio);
      window.isBroken = true;
      studio.listSaved = () => (window.isBroken ? Promise.reject(new Error('unreadable')) : real());
    })()`);
    await goThere();
    await says('The songs in this browser could not be read.');
    await page.evaluate('new Promise((done) => setTimeout(done, 1700))');
    await page.evaluate('void (window.isBroken = false)');
    await page.press('Try again');
    await page.until(`!document.querySelector('.create').innerText.includes('could not be read')`, 4000);
    await says('Songs you make or play are kept here');

    // And it says that it is looking when that takes a while.
    await page.evaluate('void (studio.listSaved = () => new Promise(() => {}))');
    await page.tap('.create-nav [title=Play]');
    await page.until('document.querySelector(".second-row")');
    await goThere();
    await says('Looking for your songs');
  }, 40_000);

  it('follows what is done to the songs under Manage', async () => {
    await arrive();
    await make('House');
    await make('Slow jazz');
    await stop();
    await page.until('document.querySelector(".create-others button")');
    await page.press('Manage');
    await page.until('document.querySelector(".saved-songs [aria-label=\'Delete House\']")');
    await page.evaluate('document.querySelector(".saved-songs [aria-label=\'Delete House\']").scrollIntoView({ block: "center" })');
    await page.tap('.saved-songs [aria-label="Delete House"]');
    await page.tap('.saved-songs .confirm .button.answer');
    await page.until('!document.querySelector(".saved-songs").innerText.includes("House")');
    await page.key('Escape');
    await page.until('!document.querySelector(".saved-songs")');
    await page.until('!document.querySelector(".create-others button")', 4000);
    await says('Songs you make or play are kept here');
  }, 40_000);

  /** Tapped where the window ends, so that what comes of it would stand below. */
  const tapAtTheEdge = async (selector: string) => {
    await page.evaluate(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: 'end' })`);
    await page.rest();
    await page.tap(selector);
  };

  it('says on the card what came of another take, in the window of a phone', async () => {
    await arrive(PHONE);
    await make('House');
    await tapAtTheEdge('.create-open .create-deeds button:last-child');
    await page.until('document.querySelector(".create-open > .create-news").innerText.includes("House, take 2 is ready")', 8000);
    await page.rest();
    expect(await inSight('.create-open > .create-news')).toBe(true);
  }, 40_000);

  it('says each time that a song is gone, and does not blame the open one', async () => {
    await arrive(PHONE);
    await make('House');
    await make('Slow jazz');
    await stop();
    await page.until('document.querySelector(".create-others button")');
    // Until the list has looked for the last time.
    await page.evaluate('new Promise((done) => setTimeout(done, 1700))');
    await page.evaluate('studio.listSaved().then((songs) => studio.deleteSaved(songs.find(({ id }) => id !== studio.currentSong).id))');
    for (const time of ['at first', 'again']) {
      await page.evaluate('void (window.before = studio.view)');
      await tapAtTheEdge('.create-others button');
      await page.until('studio.view !== window.before && studio.view.notice', 4000);
      await page.rest();
      expect(await page.text('.create-others [role=alert]'), time).toBe('That song is no longer there.');
      expect(await inSight('.create-others [role=alert]'), time).toBe(true);
    }
    expect(await page.evaluate('studio.view.project.name')).toBe('Slow jazz');
  }, 40_000);

  /** From now on what is written is taken back, as it is on a full disk. */
  const fillTheDisk = () => page.evaluate(`(() => {
    const { put } = IDBObjectStore.prototype;
    IDBObjectStore.prototype.put = function (...all) {
      const { transaction } = this;
      queueMicrotask(() => { try { transaction.abort(); } catch { /* It was taken back already. */ } });
      return put.apply(this, all);
    };
  })()`);

  it('says what to do when the open song cannot be kept', async () => {
    await arrive(PHONE);
    await fillTheDisk();
    await dispatch({ type: 'setTempo', bpm: 91 });
    await describeAs('House');
    await page.evaluate('document.activeElement.blur()');
    await page.tap('.create-go');
    await says('undo steps are lost');
    await readTheQuestion();
    await page.press('Create anyway');
    await page.until('document.querySelector(".create-news").innerText.includes("Songs and files")', 8000);
    expect(await inSight('.create-news')).toBe(true);
    expect(await page.evaluate('studio.view.project.tempo')).toBe(91);
  }, 40_000);

  it('says it at the row too, when another song does not open for that reason', async () => {
    await arrive();
    await make('House');
    await make('Slow jazz');
    await stop();
    await page.until('document.querySelector(".create-others button")');
    await fillTheDisk();
    await dispatch({ type: 'setTempo', bpm: 91 });
    await page.tap('.create-others button');
    await readTheQuestion();
    await page.press('Open anyway');
    await page.until('document.querySelector(".create-others [role=alert]")?.innerText.includes("so no other one was opened")', 8000);
    expect(await page.evaluate('[studio.view.project.name, studio.view.project.tempo]')).toEqual(['Slow jazz', 91]);
  }, 40_000);
});
