import type { ReactNode } from 'react';

/** Opens beside the app, which keeps playing. */
export function PageLink({ href, className = 'ask-link', children }: { href: string; className?: string; children: ReactNode }) {
  return (
    <a
      className={className}
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      // Everywhere else Enter takes the song back to its start.
      onKeyDown={(event) => event.key === 'Enter' && event.stopPropagation()}
    >
      {children}
    </a>
  );
}
