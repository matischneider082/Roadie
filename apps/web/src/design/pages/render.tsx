/** The pages as plain HTML, for vite.site.config.ts. Links are from the top of the website; site/build.mjs adapts them. */
import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { DesignPage } from './DesignPage';
import { FrontGear } from './FrontGear';
import { GearPage } from './GearPage';

const pages: Record<string, ReactNode> = { gear: <GearPage />, design: <DesignPage />, 'front-gear': <FrontGear /> };

export const render = (): [name: string, html: string][] =>
  // Each has ids of its own, so that two of them can stand on one page.
  Object.entries(pages).map(([name, page]) => [name, renderToStaticMarkup(page, { identifierPrefix: `${name}-` })]);
