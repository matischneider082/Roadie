import type { ReactNode } from 'react';
import { Room } from '../Room';

/**
 * What pages of the website are made of. Their measures are in site/assets/style.css, with those of the front page, so
 * that every page begins on the same line.
 */

/** The top of a page, on stage by day as well: what it is about, and one picture. `#top` leads to the header over it. */
export function Opening({ title, picture, children }: { title: string; picture: ReactNode; children: ReactNode }) {
  return (
    <div className="stage" id="top">
      <Room on="stage">
        <div className="opening shown">
          <div className="say">
            <h1>{title}</h1>
            {children}
          </div>
          {picture}
        </div>
      </Room>
    </div>
  );
}

/** A part of a page under a line of its own. */
export function Chapter({ id, title, lead, children }: { id: string; title: string; lead: ReactNode; children?: ReactNode }) {
  return (
    <section className="part" id={id}>
      <h2>{title}</h2>
      <p className="lead">{lead}</p>
      <div className="part-body">{children}</div>
    </section>
  );
}

/** A cell that says what its column is called, for a window too narrow for columns. */
export const Said = ({ what, children }: { what: string; children: ReactNode }) => (
  <>
    <span className="said">{what} </span>
    {children}
  </>
);
