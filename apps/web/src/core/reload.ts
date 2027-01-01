import { putLinkBack } from './jam/address';

/** Loads the page anew. A guest who has not been let in yet still has the invitation afterwards. */
export function reload(): void {
  putLinkBack();
  location.reload();
}
