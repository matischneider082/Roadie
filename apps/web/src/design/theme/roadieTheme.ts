/**
 * The look of Roadie (docs/develop/look.md) as an Astryx theme: `[by day, on stage]` for every colour.
 *
 * The stage is the app's own palette, read from the same file its canvases use. By day it is ivory paper with slate
 * ink, which only the website shows. After a change here, run `npm run theme` in apps/web: it writes roadie.css,
 * which the app and the website load. A test stops when that was forgotten.
 */
import { defineTheme } from '@astryxdesign/core/theme';
import { palette, STRING_COLORS } from '../../ui/controls/palette';

const READ = 'Barlow';
const HAND = "'Barlow Semi Condensed', Barlow, 'Segoe UI', sans-serif";

/** Ivory paper and slate ink. */
const day = {
  page: '#f5f1e8',
  panel: '#fffdf8',
  touch: '#e6dfcf',
  line: '#d3ccbd',
  engraved: '#8b8778',
  ink: '#1b201f',
  quiet: '#565f5c',
} as const;
/** Something went wrong, or cannot be taken back. Not the red of recording, and never the only sign of it. */
const careful: [string, string] = ['#a3231a', '#ff8a80'];

const ink: [string, string] = [day.ink, palette.ivory];
const quiet: [string, string] = [day.quiet, palette.quiet];
const engraved: [string, string] = [day.engraved, palette.engraved];
const line: [string, string] = [day.line, palette.hair];
const panel: [string, string] = [day.panel, palette.body];
const touch: [string, string] = [day.touch, palette.touch];

export const roadieTheme = defineTheme({
  name: 'roadie',
  typography: {
    // 18 px is read from a chair, and one step down is 15. Nothing is smaller.
    scale: { base: 18, ratio: 1.2 },
    body: { family: READ, fallbacks: "'Segoe UI', system-ui, sans-serif" },
    heading: { family: READ, fallbacks: "'Segoe UI', system-ui, sans-serif", weight: '500' },
    code: { family: 'SF Mono', fallbacks: "ui-monospace, 'Cascadia Mono', Menlo, monospace" },
  },
  // As an answer only: 120 ms under a finger, 160 ms for what opens.
  motion: { fast: 120, medium: 160, ratio: 0.75 },
  tokens: {
    '--color-background-body': [day.page, palette.ground],
    '--color-background-surface': [day.page, palette.ground],
    '--color-background-card': panel,
    '--color-background-popover': [day.panel, palette.touch],
    '--color-background-muted': touch,
    '--color-background-inverted': ink,
    '--color-text-primary': ink,
    '--color-text-secondary': quiet,
    '--color-text-disabled': engraved,
    '--color-text-accent': ink,
    '--color-icon-primary': ink,
    '--color-icon-secondary': quiet,
    '--color-icon-disabled': engraved,
    '--color-icon-accent': ink,
    // The one filled answer on a screen.
    '--color-accent': ink,
    '--color-on-accent': [day.page, palette.low],
    '--color-accent-muted': touch,
    '--color-neutral': touch,
    '--color-border': line,
    '--color-border-emphasized': engraved,
    '--color-border-control': engraved,
    '--color-track': line,
    '--color-skeleton': line,
    // Neither amber, which means "on", nor green, which is the G string: words say what happened.
    '--color-error': careful,
    '--color-on-error': [day.panel, palette.low],
    '--color-text-error': careful,
    '--color-warning': careful,
    '--color-on-warning': [day.panel, palette.low],
    '--color-text-warning': careful,
    '--color-success': ink,
    '--color-on-success': [day.page, palette.low],
    '--color-text-success': ink,
    '--color-info': quiet,
    '--color-on-info': [day.panel, palette.low],
    '--color-text-info': quiet,
    '--color-error-muted': touch,
    '--color-on-error-muted': careful,
    '--color-warning-muted': touch,
    '--color-on-warning-muted': careful,
    '--color-success-muted': touch,
    '--color-on-success-muted': ink,
    '--color-info-muted': touch,
    '--color-on-info-muted': ink,
    // Under a pointer and a finger, and behind what opens over the page.
    '--color-overlay-hover': ['rgb(27 32 31 / 0.06)', 'rgb(241 236 224 / 0.08)'],
    '--color-overlay-pressed': ['rgb(27 32 31 / 0.12)', 'rgb(241 236 224 / 0.16)'],
    '--color-overlay': ['rgb(27 32 31 / 0.4)', 'rgb(17 21 21 / 0.6)'],

    // The smallest is what a finger needs. The large one is hit without looking.
    '--size-element-sm': '48px',
    '--size-element-md': '48px',
    '--size-element-lg': '64px',
    '--radius-inner': '4px',
    '--radius-element': '8px',
    '--radius-container': '10px',
    '--radius-page': '10px',
    '--font-size-xs': '0.9375rem',
    '--font-size-sm': '0.9375rem',
    '--text-heading-1-leading': '1.12',
    '--text-heading-2-leading': '1.12',
    '--text-heading-3-leading': '1.2',
    '--text-body-leading': '1.5',
    '--text-supporting-leading': '1.4',
    '--shadow-low': 'none',
    '--shadow-med': '0 12px 30px light-dark(rgb(27 32 31 / 0.18), rgb(17 21 21 / 0.72))',
    '--shadow-high': '0 12px 30px light-dark(rgb(27 32 31 / 0.18), rgb(17 21 21 / 0.72))',
    '--focus-outline-color': ink,
  },
  /** What Astryx has no name for. The same in both modes, unless there are two. */
  localTokens: {
    '--roadie-hand': HAND,
    // What can be chosen and is not: between a name and a second line.
    '--roadie-choice': [day.quiet, palette.choice],
    // On, and nothing else.
    '--roadie-lamp': palette.lamp,
    '--roadie-halo': palette.halo,
    // Separate the session invitation from the warm player button on slate.
    '--roadie-session': '#94dfcd',
    // Recording, and nothing else.
    '--roadie-record': palette.record,
    // As guitarists count: 1 is the high e, 6 the low E. Strings and what they played, and nothing else.
    '--roadie-string-1': STRING_COLORS[1],
    '--roadie-string-2': STRING_COLORS[2],
    '--roadie-string-3': STRING_COLORS[3],
    '--roadie-string-4': STRING_COLORS[4],
    '--roadie-string-5': STRING_COLORS[5],
    '--roadie-string-6': STRING_COLORS[6],
    // The stage itself, for what stands on slate by day as well.
    '--roadie-stage-top': palette.top,
    '--roadie-stage': palette.ground,
    '--roadie-stage-low': palette.low,
    // What amps and cabinets are made of. They stay under the rest.
    '--roadie-walnut': '#2b211a',
    '--roadie-walnut-edge': '#423124',
    '--roadie-anodized': '#262e2c',
    '--roadie-anodized-hi': '#343f3c',
    '--roadie-brass': '#d4a65a',
  },
  components: {
    button: {
      base: { fontFamily: HAND, fontWeight: '500', fontSize: '1.125rem', borderRadius: '9999px', paddingInline: '22px' },
      'variant:secondary': {
        backgroundColor: 'transparent',
        borderWidth: '1.5px',
        borderStyle: 'solid',
        borderColor: 'var(--color-border-emphasized)',
      },
    },
    // No boxes. What belongs together begins under a line, and space does the rest.
    card: {
      base: {
        backgroundColor: 'transparent',
        borderWidth: '1px 0 0',
        borderStyle: 'solid',
        borderColor: 'var(--color-border)',
        borderRadius: '0',
      },
    },
    heading: { base: { letterSpacing: '-0.012em', textWrap: 'balance' } },
    link: {
      base: {
        textDecorationLine: 'underline',
        textDecorationColor: 'var(--color-border-emphasized)',
        textDecorationThickness: '1.5px',
        textUnderlineOffset: '0.2em',
      },
    },
    // As a slider: a dim line, and ivory as far as it goes.
    'progress-bar-track': { base: { height: '5px', borderRadius: '3px' } },
    'progress-bar-fill': { base: { borderRadius: '3px' } },
    // Where you are is ivory with a line under it. Never a pill, never a lamp.
    tab: { base: { fontFamily: HAND, fontWeight: '500' } },
    'table-header-cell': { base: { fontFamily: HAND, fontWeight: '500', color: 'var(--color-text-secondary)' } },
    token: { base: { fontFamily: HAND, fontWeight: '500' } },
  },
});
