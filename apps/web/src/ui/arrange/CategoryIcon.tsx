import type { Category } from '../../core/model';
import { Icon, type IconName } from '../controls';

export const CATEGORIES: readonly Category[] = ['keys', 'organ', 'guitar', 'bass', 'pads', 'leads', 'drums'];
export const CATEGORY_NAMES: Record<Category, string> = {
  keys: 'Keys',
  organ: 'Organ',
  guitar: 'Guitar',
  bass: 'Bass',
  pads: 'Pads',
  leads: 'Leads',
  drums: 'Drums',
};

const icons: Record<Category, IconName> = {
  keys: 'keys',
  organ: 'organ',
  guitar: 'guitar',
  bass: 'bass',
  pads: 'pads',
  leads: 'leads',
  drums: 'drum',
};

/** What kind of instrument a track is. */
export const CategoryIcon = ({ category, size = 24 }: { category: Category; size?: number }) => <Icon name={icons[category]} size={size} />;
