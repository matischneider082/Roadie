/** Open notes for strings 1 to 6, like `InputConfig.tuning`: the high e comes first. */
export type Tuning = readonly [number, number, number, number, number, number];

export const TUNINGS: readonly { name: string; tuning: Tuning }[] = [
  { name: 'Standard', tuning: [64, 59, 55, 50, 45, 40] },
  { name: 'Drop D', tuning: [64, 59, 55, 50, 45, 38] },
  { name: 'Half step down', tuning: [63, 58, 54, 49, 44, 39] },
  { name: 'DADGAD', tuning: [62, 57, 55, 50, 45, 38] },
  { name: 'Open G', tuning: [62, 59, 55, 50, 43, 38] },
];

export const sameTuning = (a: readonly number[], b: readonly number[]): boolean => a.every((key, i) => key === b[i]);
