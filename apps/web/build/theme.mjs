/** Writes the style sheet of the theme: npm run theme. Vite reads the TypeScript it is made from. */
import { writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { runnerImport } from 'vite';

const web = resolve(import.meta.dirname, '..');
const { module } = await runnerImport(join(web, 'build/theme-styles.ts'), { root: web, configFile: false, logLevel: 'error' });
writeFileSync(join(web, 'src/design/theme/roadie.css'), module.themeStyles());
