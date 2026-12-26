import type { InstrumentEntry } from '../../ui/showroom/catalog';

/** How large the picture of an instrument is, twice what a page shows. Those that stand beside each other are alike. */
export function frameOf({ model }: Pick<InstrumentEntry, 'model'>): { width: number; height: number; lying: boolean } {
  if (model === 'studioBass' || model === 'bass') return { width: 1600, height: 468, lying: true };
  if (['violin', 'viola', 'cello', 'uprightBass'].includes(model)) return { width: 620, height: 1080, lying: false };
  return { width: 960, height: 780, lying: false };
}
