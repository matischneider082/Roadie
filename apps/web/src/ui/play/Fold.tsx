import { IconButton } from '../controls';
import { folded } from '../frame/state';

export function Fold({ panel }: { panel: 'sounds' | 'instrument' }) {
  const closed = folded.use() === panel;
  return (
    <IconButton
      className="fold"
      icon="chevron"
      label={`${closed ? 'Show' : 'Collapse'} ${panel}`}
      aria-expanded={!closed}
      onClick={() => folded.set(closed ? 'none' : panel)}
    />
  );
}
