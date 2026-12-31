/** The page in index.html and its script stand by themselves, so what they repeat of the app is held together here. */
import { readFileSync } from 'node:fs';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { StartupError, type Cause } from '../src/StartupError';
import { Button } from '../src/ui/controls/Button';
import { AT_REST, GAUGES } from '../src/ui/controls/palette';

const read = (name: string) => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
const html = read('index.html');
const script = read('public/opening.js');
/** What is run, without what is only said about it. */
const code = script.replace(/\/\*.*?\*\/|\/\/[^\n]*/gs, '');

describe('the page before the app', () => {
  it('has the strings of the start screen', () => {
    const strings = [1, 2, 3, 4, 5, 6].map((string) => `<line x2="100%" stroke="${AT_REST[string]}" stroke-width="${GAUGES[string]}" />`);
    expect(html.match(/<line [^>]*>/g)).toEqual(strings);
  });

  it('has the button of the start screen, which only shows once it does something', () => {
    const button = renderToStaticMarkup(createElement(Button, { size: 'large', variant: 'answer', hidden: true }, 'Try again'));
    const classes = (text: string) => /class="([^"]+)"/.exec(text)![1]!.split(' ').sort();
    const [mine] = html.match(/<button.*<\/button>/) ?? [''];
    expect(classes(mine)).toEqual(classes(button));
    expect(mine.replace(/ class="[^"]+"/, '')).toBe(button.replace(/ class="[^"]+"/, '').replace(' hidden=""', ' hidden'));
  });

  it.each<Cause>(['connection', 'browser'])('says the same as the app when it cannot start (%s)', (cause) => {
    const said = renderToStaticMarkup(createElement(StartupError, { reason: '', cause }));
    const words = [/<h1[^>]*>([^<]+)</, /<p[^>]*>([^<]+)</].map((one) => one.exec(said)![1]);
    expect(script).toContain(`say('${words[0]}', '${words[1]}')`);
  });

  it('keeps to what the page may do wherever it is served: no script and no style of its own', () => {
    expect(html.match(/<script(?![^>]* src=)[^>]*>|<style|\sstyle=|\son[a-z]+=/g)).toBeNull();
  });

  it('is not taken for the start screen by those who wait for its button', () => {
    const classes = [...html.matchAll(/class="([^"]*)"/g)].flatMap(([, names]) => names!.split(' '));
    expect(classes).toContain('start-screen');
    expect(classes).not.toContain('start-button');
  });

  // Whoever cannot read the app has to be told so by this.
  it('has a script that a browser of ten years ago can read', () => {
    expect(() => new Function(code)).not.toThrow();
    expect(code.match(/=>|`|\?\.|\?\?|\.\.\.|\b(?:let|const|class|async|await|import|export)\b|,\s*\)/g)).toBeNull();
  });

  it('tells the app before it loads the page anew, because that may have taken something out of the address', () => {
    const order: string[] = [];
    const window = new EventTarget();
    window.addEventListener('reload', () => order.push('told'));
    const button = { hidden: true, onclick: () => {} };
    const document = { getElementById: () => ({ querySelector: () => button }) };
    const atOnce = (then: () => void) => then();
    new Function('window', 'document', 'location', 'setTimeout', code)(window, document, { reload: () => order.push('loaded') }, atOnce);
    button.onclick();
    expect(order).toEqual(['told', 'loaded']);
  });

  it('shows its button when it says that it may take long', () => {
    const seconds = Number(/start-late 0s (\d+)s both/.exec(read('src/opening.css'))![1]);
    expect(code).toContain(`LONG_MS = ${seconds * 1000}`);
  });
});
