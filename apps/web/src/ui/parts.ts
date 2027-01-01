/** What is not needed for the first screen, and so is fetched when it is wanted; see Fetched.tsx. */
import { part } from './Fetched';

export const arrange = part(async () => (await import('./arrange/ArrangeView')).ArrangeView);
export const create = part(async () => (await import('./create/CreateView')).CreateView);
export const mix = part(async () => (await import('./mix/MixView')).MixView);
export const tuner = part(async () => (await import('./tuner/TunerView')).TunerView);
export const askRoadie = part(async () => (await import('./ai/AskPanel')).AskPanel);
export const controller = part(async () => (await import('./controller')).ControllerView);
export const playSong = part(async () => (await import('./songs/PlaySong')).PlaySong);
export const guitarShowroom = part(async () => (await import('./showroom/GuitarShowroom')).GuitarShowroom);
