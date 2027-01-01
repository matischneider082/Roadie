/** Millimetres in each unit that the catalogue uses. */
const UNITS = { in: 25.4, cm: 10, mm: 1 };

/**
 * How long an instrument is: always millimetres first and inches behind, so that one can be compared with another
 * and every player finds the unit they know. Drums and speakers go by their inches everywhere, so leave those alone.
 */
export const inBothUnits = (text: string): string =>
  text.replace(/(\d+(?:\.\d+)?) (in|cm|mm)\b/, (_, number: string, unit: keyof typeof UNITS) => {
    const mm = Number(number) * UNITS[unit];
    return `${Math.round(mm)} mm (${unit === 'in' ? number : Math.round(mm / 2.54) / 10} in)`;
  });
