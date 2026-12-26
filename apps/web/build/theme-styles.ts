import { generateThemeCSS } from '@astryxdesign/core/theme';
import { roadieTheme } from '../src/design/theme/roadieTheme';

/**
 * The style sheet of the theme, as src/design/theme/roadie.css holds it. The command-line tool of Astryx writes the
 * same one, but brings along eighty packages, some with licences that are not on our list.
 */
export function themeStyles(): string {
  const warnings: string[] = [];
  const { prose, component } = generateThemeCSS(roadieTheme, warnings);
  if (warnings.length > 0) throw new Error(warnings.join('\n'));
  return `/* Made from roadieTheme.ts by npm run theme. Do not edit. */

@layer reset, astryx-base, astryx-theme;

@layer reset {
${prose}
}

@layer reset {
  :root { color-scheme: light dark; }
}

@layer astryx-theme {
  html[data-theme="light"] { color-scheme: light; }
  html[data-theme="dark"] { color-scheme: dark; }

${component}
}
`;
}
