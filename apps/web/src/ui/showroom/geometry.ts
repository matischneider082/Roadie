import type { Archetype } from './guitars';
import { curve, inset, MAT, meshBuilder, oval, relax, ribbon, smooth, type GuitarMesh, type Part, type Point, type Section, type StringPath, type Vector } from './mesh';
import { orchestraMesh, ORCHESTRA, type OrchestraModel } from './orchestra';

export { MAT, type GuitarMesh, type Part, type Point, type StringPath };

// Follow the treble side from the tail to the neck pocket, then the bass side back to the tail.
const outlines: Record<Archetype, Point[]> = {
  singleCut: [
    [0, -2.05],
    [0.77, -1.92],
    [1.3, -1.48],
    [1.45, -0.86],
    [1.27, -0.34],
    [0.93, 0.12],
    [0.84, 0.49],
    [1, 0.87],
    [1.02, 1.19],
    [0.91, 1.33],
    [0.72, 1.13],
    [0.51, 1.04],
    [0.31, 1.21],
    [0.26, 1.61],
    [-0.33, 1.65],
    [-0.85, 1.53],
    [-1.13, 1.15],
    [-1.1, 0.7],
    [-0.9, 0.25],
    [-1.04, -0.13],
    [-1.38, -0.57],
    [-1.45, -1.02],
    [-1.23, -1.57],
    [-0.7, -1.96],
  ],
  doubleCut: [
    [0, -2.03],
    [0.83, -1.88],
    [1.39, -1.42],
    [1.48, -0.8],
    [1.17, -0.15],
    [0.97, 0.43],
    [1.1, 0.98],
    [1, 1.38],
    [0.81, 1.5],
    [0.73, 1.2],
    [0.54, 0.86],
    [0.27, 0.9],
    [0.22, 1.38],
    [-0.29, 1.48],
    [-0.48, 1.29],
    [-0.69, 1.54],
    [-0.85, 2.05],
    [-1.06, 2.14],
    [-1.24, 1.77],
    [-1.2, 1.23],
    [-0.97, 0.31],
    [-1.15, -0.28],
    [-1.49, -0.95],
    [-1.36, -1.51],
    [-0.8, -1.9],
  ],
  slabSingleCut: [
    [0, -1.98],
    [0.91, -1.85],
    [1.39, -1.44],
    [1.42, -0.81],
    [1.03, -0.12],
    [0.91, 0.27],
    [1.08, 0.79],
    [1.05, 1.29],
    [0.91, 1.46],
    [0.76, 1.22],
    [0.55, 1.02],
    [0.33, 1.09],
    [0.24, 1.52],
    [-0.38, 1.56],
    [-0.95, 1.46],
    [-1.22, 1.15],
    [-1.13, 0.58],
    [-0.98, 0.17],
    [-1.16, -0.31],
    [-1.46, -0.98],
    [-1.31, -1.59],
    [-0.76, -1.91],
  ],
  semiHollow: [
    [0, -2.18],
    [0.99, -1.96],
    [1.59, -1.28],
    [1.58, -0.65],
    [1.11, 0.09],
    [1.14, 0.62],
    [1.35, 1.26],
    [1.21, 1.69],
    [0.87, 1.82],
    [0.65, 1.6],
    [0.47, 1.23],
    [0.27, 1.19],
    [0, 1.49],
    [-0.27, 1.19],
    [-0.47, 1.23],
    [-0.65, 1.6],
    [-0.87, 1.82],
    [-1.21, 1.69],
    [-1.35, 1.26],
    [-1.14, 0.62],
    [-1.11, 0.09],
    [-1.58, -0.65],
    [-1.59, -1.28],
    [-0.99, -1.96],
  ],
  junior: [
    [0, -1.96],
    [0.86, -1.82],
    [1.33, -1.37],
    [1.37, -0.78],
    [0.94, 0.08],
    [1.01, 0.65],
    [1.19, 1.32],
    [1.07, 1.52],
    [0.81, 1.49],
    [0.51, 1.06],
    [0.27, 1.09],
    [0.17, 1.33],
    [-0.26, 1.35],
    [-0.52, 1.17],
    [-0.81, 1.61],
    [-1.08, 1.69],
    [-1.24, 1.26],
    [-0.93, 0.29],
    [-1.01, -0.19],
    [-1.4, -0.92],
    [-1.29, -1.46],
    [-0.77, -1.85],
  ],
  superCut: [
    [0, -1.91],
    [0.81, -1.81],
    [1.36, -1.35],
    [1.42, -0.84],
    [0.97, 0.1],
    [0.98, 0.76],
    [1.14, 1.53],
    [1.07, 1.68],
    [0.94, 1.54],
    [0.57, 0.79],
    [0.31, 0.71],
    [0.24, 1.18],
    [-0.23, 1.28],
    [-0.46, 1.15],
    [-0.73, 1.54],
    [-1.13, 2.23],
    [-1.24, 2.12],
    [-1.18, 1.33],
    [-0.93, 0.34],
    [-1.18, -0.41],
    [-1.42, -1.02],
    [-1.22, -1.54],
    [-0.67, -1.85],
  ],
  archtop: [
    [0, -2.26],
    [0.88, -2.07],
    [1.57, -1.54],
    [1.71, -0.89],
    [1.45, -0.29],
    [1.04, 0.15],
    [1.02, 0.56],
    [1.27, 1.15],
    [1.2, 1.62],
    [1.03, 1.76],
    [0.85, 1.53],
    [0.5, 1.3],
    [0.27, 1.43],
    [0.21, 1.87],
    [-0.41, 1.86],
    [-1.08, 1.56],
    [-1.31, 1.04],
    [-1, 0.31],
    [-1.09, -0.02],
    [-1.64, -0.63],
    [-1.68, -1.18],
    [-1.28, -1.86],
    [-0.64, -2.16],
  ],
  dreadnought: [
    [0, -2.29],
    [0.94, -2.15],
    [1.54, -1.7],
    [1.66, -1.04],
    [1.49, -0.47],
    [1.27, 0.12],
    [1.39, 0.91],
    [1.29, 1.5],
    [0.82, 1.86],
    [0, 1.99],
    [-0.82, 1.86],
    [-1.29, 1.5],
    [-1.39, 0.91],
    [-1.27, 0.12],
    [-1.49, -0.47],
    [-1.66, -1.04],
    [-1.54, -1.7],
    [-0.94, -2.15],
  ],
  classical: [
    [0, -2.13],
    [0.84, -1.98],
    [1.42, -1.49],
    [1.52, -0.89],
    [1.28, -0.31],
    [1.01, 0.24],
    [1.17, 0.93],
    [1.08, 1.51],
    [0.66, 1.86],
    [0, 1.98],
    [-0.66, 1.86],
    [-1.08, 1.51],
    [-1.17, 0.93],
    [-1.01, 0.24],
    [-1.28, -0.31],
    [-1.52, -0.89],
    [-1.42, -1.49],
    [-0.84, -1.98],
  ],
  studioBass: [
    [0, -2.17],
    [0.85, -1.96],
    [1.38, -1.35],
    [1.36, -0.74],
    [0.93, 0.46],
    [1.13, 1.41],
    [1.04, 1.82],
    [0.84, 1.78],
    [0.65, 1.23],
    [0.41, 1.02],
    [0.24, 1.23],
    [0.19, 1.71],
    [-0.26, 1.75],
    [-0.52, 1.61],
    [-0.89, 2.42],
    [-1.16, 2.52],
    [-1.28, 2.1],
    [-0.94, 0.63],
    [-1.07, -0.06],
    [-1.53, -0.96],
    [-1.44, -1.59],
    [-0.86, -2.05],
  ],
};

// Catmull–Rom interpolation keeps the horn tips at the drafted control points.
export function bodyOutline(id: Archetype): Point[] {
  return relax(smooth(outlines[id], 7), 9);
}

/**
 * The headstocks, from the nut up, in decimetres like everything here: about 18 cm for a guitar. Each begins under the nut. The shapes are ours. Those
 * of the well-known makers are their trademarks, so none of these is a copy of one.
 */
const mirrored = (half: Point[]): Point[] => [...half, ...half.slice(0, -1).reverse().map(([x, y]): Point => [-x, y])];
const HEADS: Record<Archetype, Point[]> = {
  // Three a side. The first half goes up the treble side to the crest.
  singleCut: mirrored([[0.14, -0.12], [0.216, 0], [0.262, 0.1], [0.35, 0.23], [0.378, 0.46], [0.372, 0.84], [0.388, 1.2], [0.436, 1.52], [0.385, 1.68], [0.24, 1.665], [0.11, 1.715], [0, 1.77]]),
  semiHollow: mirrored([[0.14, -0.12], [0.216, 0], [0.262, 0.1], [0.35, 0.23], [0.378, 0.46], [0.37, 0.84], [0.382, 1.2], [0.415, 1.48], [0.362, 1.66], [0.2, 1.735], [0, 1.755]]),
  archtop: mirrored([[0.14, -0.12], [0.216, 0], [0.262, 0.1], [0.352, 0.23], [0.382, 0.46], [0.378, 0.84], [0.4, 1.2], [0.448, 1.44], [0.416, 1.6], [0.265, 1.645], [0.145, 1.735], [0.075, 1.87], [0, 1.915]]),
  junior: mirrored([[0.14, -0.12], [0.216, 0], [0.256, 0.1], [0.338, 0.23], [0.362, 0.46], [0.357, 0.88], [0.345, 1.28], [0.305, 1.55], [0.17, 1.655], [0, 1.675]]),
  dreadnought: mirrored([[0.14, -0.12], [0.216, 0], [0.25, 0.08], [0.33, 0.17], [0.35, 0.36], [0.357, 0.88], [0.37, 1.38], [0.378, 1.62], [0.366, 1.72], [0.31, 1.766], [0.16, 1.774], [0, 1.775]]),
  classical: mirrored([[0.18, -0.12], [0.271, 0], [0.3, 0.09], [0.366, 0.19], [0.376, 0.55], [0.376, 1.08], [0.386, 1.47], [0.36, 1.64], [0.255, 1.68], [0.17, 1.775], [0.085, 1.865], [0, 1.885]]),
  // All on the bass side, which leans over so that every string runs straight from the nut to its post.
  doubleCut: [[0.14, -0.12], [0.216, 0], [0.245, 0.12], [0.306, 0.32], [0.322, 0.58], [0.288, 0.84], [0.27, 1.08], [0.312, 1.32], [0.395, 1.52], [0.41, 1.72], [0.325, 1.86], [0.185, 1.9], [0.055, 1.82], [-0.045, 1.64], [-0.142, 1.32], [-0.24, 0.96], [-0.332, 0.6], [-0.376, 0.28], [-0.31, 0.1], [-0.216, 0], [-0.14, -0.12]],
  slabSingleCut: [[0.14, -0.12], [0.216, 0], [0.232, 0.12], [0.262, 0.32], [0.272, 0.62], [0.26, 0.96], [0.268, 1.3], [0.296, 1.56], [0.262, 1.76], [0.155, 1.84], [0.045, 1.79], [-0.045, 1.62], [-0.142, 1.32], [-0.24, 0.96], [-0.332, 0.6], [-0.37, 0.28], [-0.3, 0.1], [-0.216, 0], [-0.14, -0.12]],
  superCut: [[0.14, -0.12], [0.216, 0], [0.24, 0.12], [0.288, 0.32], [0.3, 0.64], [0.292, 0.98], [0.318, 1.3], [0.378, 1.6], [0.472, 1.93], [0.455, 1.985], [0.25, 1.9], [0.06, 1.8], [-0.045, 1.62], [-0.142, 1.32], [-0.24, 0.96], [-0.332, 0.6], [-0.376, 0.28], [-0.31, 0.1], [-0.216, 0], [-0.14, -0.12]],
  studioBass: [[0.13, -0.12], [0.202, 0], [0.25, 0.14], [0.335, 0.36], [0.352, 0.66], [0.32, 0.98], [0.322, 1.28], [0.388, 1.58], [0.452, 1.86], [0.42, 2.08], [0.27, 2.19], [0.09, 2.13], [-0.06, 1.9], [-0.17, 1.52], [-0.29, 1.1], [-0.39, 0.68], [-0.42, 0.34], [-0.33, 0.13], [-0.202, 0], [-0.13, -0.12]],
};

// Derive the picker and runtime allowlist from the same silhouettes as the renderer.
const stageModels = [
  'drumKit',
  'grandPiano',
  'stagePiano',
  'organ',
  'synth',
  'trumpet',
  'saxophone',
  'ampHead',
  'cabCombo',
  'cab2x12',
  'cabStack',
  'cab8x10',
  'tapeMachine',
  'studioMic',
  'dynamicMic',
  'ribbonMic',
  'micPair',
  'roomMic',
  'mutedTrumpet',
  'drumMachine',
  'signalDirect',
  'pedalFx',
] as const;
export type ShowcaseModel = Archetype | 'bass' | OrchestraModel | (typeof stageModels)[number];
export const SHOWCASE_MODELS: readonly ShowcaseModel[] = [
  ...(Object.keys(outlines) as Archetype[]),
  'bass',
  ...ORCHESTRA,
  ...stageModels,
];

// Keep the original catalog entry point for miniature and audition callers.
export function buildGuitar(id: Archetype): GuitarMesh {
  return buildShowcaseModel(id);
}

// Retain the ten guitar drafts and use their scale construction for the two longer basses.
export function buildShowcaseModel(model: ShowcaseModel): GuitarMesh {
  if (stageModels.some((entry) => entry === model)) return stageMesh(model);
  if (ORCHESTRA.some((entry) => entry === model)) return orchestraMesh(model as OrchestraModel);
  const five = model === 'bass';
  const id = five ? 'studioBass' : (model as Archetype);
  const { materials, indices, parts, strings, vertex, connect, solid, sheet, plate, disk, rod, finish } = meshBuilder();
  // Work in decimetres with the strings along +Y and the lacquer facing +Z.
  const bass = id === 'studioBass',
    nylon = id === 'classical',
    acoustic = nylon || id === 'dreadnought';
  const hollow = id === 'archtop' || id === 'semiHollow',
    slab = id === 'slabSingleCut',
    modern = id === 'superCut';
  const inline = slab || id === 'doubleCut' || modern || bass,
    bound = hollow || acoustic || id === 'singleCut';
  const nut = five ? 8.08 : bass ? 7.72 : slab || modern || id === 'doubleCut' ? 5.76 : nylon ? 5.83 : 5.62;
  const bridge = -0.78,
    count = five ? 5 : bass ? 4 : 6,
    frets = five ? 22 : modern ? 24 : bass ? 20 : 22;
  const depth = acoustic ? 0.78 : id === 'archtop' ? 0.56 : hollow ? 0.36 : 0.24;
  const outline = bodyOutline(id);

  // The central crown meets a lower forearm rest on the upper bass-side edge.
  function crown(x: number, y: number): number {
    // Thin tops have very little arch, while hollow and carved instruments catch a broad moving highlight.
    const rise = hollow || id === 'singleCut' ? 0.145 : inline && !slab ? 0.065 : 0.019;
    const relief = inline && !slab ? 0.075 * Math.max(0, -x - 0.5 * y - 0.98) ** 2 : 0;
    return 0.32 - rise * (x * x * 0.4 + y * y * 0.19) - relief;
  }

  // Integrate a rolled edge around the actual cutaways, then fill the crown in horizontal strips.
  function body(): void {
    // The local tangent controls each bevel normal independently of the body's centre.
    const bevel = slab || acoustic ? 0.032 : modern ? 0.09 : 0.056;
    const edge = outline.map(([x, y], i) => {
      // Average adjacent tangents so the entire perimeter reflects smoothly.
      const a = outline.at(i - 1)!,
        b = outline[(i + 1) % outline.length]!;
      const length = Math.hypot(b[1] - a[1], a[0] - b[0]);
      return { x, y, nx: (b[1] - a[1]) / length, ny: (a[0] - b[0]) / length };
    });
    // Sample both quarter circles and a narrow binding strip above the side wall.
    const rings: [number, number, number, number][] = [
      [bevel, -depth, -Math.PI / 2, MAT.side],
      [0.25 * bevel, -depth + 0.23 * bevel, -0.78, MAT.side],
      [0, -depth + bevel, 0, MAT.side],
      [0, -bevel - 0.035, 0, MAT.side],
      [0, -bevel, 0, bound ? MAT.binding : MAT.side],
      [0.13 * bevel, -0.5 * bevel, 0.52, bound ? MAT.binding : MAT.lacquer],
      [0.5 * bevel, -0.13 * bevel, 1.05, MAT.lacquer],
      [bevel, 0, Math.PI / 2, MAT.lacquer],
    ];
    // Retain the previous loop to stitch each neighbouring pair.
    let previous: number[] = [];
    for (const [k, [inset, z, angle, material]] of rings.entries()) {
      // Moving the ring along its own normals keeps the horn tips rounded.
      const ring = edge.map(({ x, y, nx, ny }) => {
        // Apply the carving only to the front of the instrument.
        const px = x - nx * inset,
          py = y - ny * inset;
        return vertex(
          px,
          py,
          z + (k > 2 ? crown(px, py) : 0),
          [nx * Math.cos(angle), ny * Math.cos(angle), Math.sin(angle)],
          material,
        );
      });
      if (previous.length) connect(previous, ring);
      previous = ring;
    }
    // Split each band at all vertices, so even narrow negative spaces between the horns stay open.
    const rim = edge.map(({ x, y, nx, ny }): Point => [x - nx * bevel, y - ny * bevel]);
    const heights = [...new Set(rim.map((p) => p[1]))].sort((a, b) => a - b);
    for (let h = 1; h < heights.length; h++) {
      // Linear intersections at both ends of each strip follow the sampled spline exactly.
      const lo = heights[h - 1]!,
        hi = heights[h]!,
        mid = (lo + hi) / 2;
      const cuts: Point[] = [];
      for (const [i, [x, y]] of rim.entries()) {
        // A horizontal edge cannot cross the strict interior of a scan band.
        const [bx, by] = rim.at(i - 1)!;
        if (y > mid === by > mid) continue;
        // Interpolate both strip endpoints on the same edge to avoid cracks.
        const slope = (bx - x) / (by - y);
        cuts.push([x + (lo - y) * slope, x + (hi - y) * slope]);
      }
      cuts.sort((a, b) => a[0] + a[1] - b[0] - b[1]);
      for (let i = 1; i < cuts.length; i += 2) {
        // Subdivide across the grain to capture the arch without flattening the centre.
        const left = cuts[i - 1]!,
          right = cuts[i]!;
        const steps = Math.max(1, Math.ceil(Math.max(right[0] - left[0], right[1] - left[1]) * 7));
        for (const back of [false, true]) {
          for (let s = 0; s <= (back ? 1 : steps); s++) {
            for (const row of [0, 1] as const) {
              // The height gradient supplies a smooth normal across independent strips.
              const x = left[row] + (right[row] - left[row]) * (back ? s : s / steps),
                y = row ? hi : lo;
              const z = crown(x, y);
              if (back) vertex(x, y, -depth, [0, 0, -1], MAT.back);
              else vertex(x, y, z, [z - crown(x + 0.001, y), z - crown(x, y + 0.001), 0.001], MAT.lacquer);
            }
            if (s) {
              // Each pair of new samples closes a quad with the preceding pair.
              const n = materials.length - 4;
              if (back) indices.push(n, n + 1, n + 2, n + 2, n + 1, n + 3);
              else indices.push(n, n + 2, n + 1, n + 2, n + 3, n + 1);
            }
          }
        }
      }
    }
    parts.push({ outline, bottom: -depth, top: 0.32, material: MAT.lacquer });
  }

  // Use a tempered scale for fret spacing, with a wider nut on the nylon model.
  function neck(): void {
    // String lengths halve at the octave and the second octave.
    const fret = (i: number) => bridge + (nut - bridge) * 2 ** (-i / 12);
    // Extend the long-scale heel past the twentieth fret into the body pocket.
    const end = bass ? 1.54 : fret(frets) - 0.075,
      w = nylon ? 0.271 : bass ? 0.202 : 0.216;
    const taper: Point[] = [
      [-0.302, end],
      [0.302, end],
      [w, nut],
      [-w, nut],
    ];
    solid(taper, 0.045, 0.362, MAT.neck, 0.085);
    solid(taper, 0.338, 0.393, bound ? MAT.binding : MAT.board, 0.015);
    solid(
      taper.map(([x, y]) => [x * 0.976, y]),
      0.389,
      0.406,
      MAT.board,
      0.012,
    );
    for (let i = 1; i <= frets; i++) {
      // Keep the marker equidistant from its two adjacent fret wires.
      const y = fret(i),
        mid = (y + fret(i - 1)) / 2,
        half = w + ((0.298 - w) * (nut - y)) / (nut - end);
      plate(0, y, half * 2, 0.014, 0.423, MAT.metal, 0.017);
      if (![3, 5, 7, 9, 12, 15, 17, 19, 21, 24].includes(i) || nylon) continue;
      if (bound && !acoustic) {
        // A cut pearl trapezoid or block distinguishes the carved and hollow necks.
        const h = Math.min(0.072, (mid - y) * 0.56),
          a = half * 0.62,
          b = hollow ? a : half * 0.46;
        solid(
          [
            [-a, mid - h],
            [a, mid - h],
            [b, mid + h],
            [-b, mid + h],
          ],
          0.406,
          0.411,
          MAT.pearl,
        );
      } else {
        for (const x of i % 12 ? [0] : [-0.101, 0.101]) disk(x, mid, 0.033, 0.413, slab ? MAT.dark : MAT.pearl, 0.006);
      }
    }
    plate(0, nut, w * 2, 0.056, 0.456, MAT.binding, 0.056);
    // Every string lies in a slot of its own.
    for (let i = 0; i < count; i++) plate(atNut(i), nut, 2.6 * gauge(i), 0.057, 0.457, MAT.recess, 0.004);
  }

  // Where a string crosses the nut, from the low E on the bass side, and how thick it is.
  const atNut = (i: number) => (i / (count - 1) - 0.5) * (nylon ? 0.42 : 0.35);
  const gauge = (i: number) => (bass ? 0.017 : 0.0108) * (1 - (0.57 * i) / (count - 1));

  // One machine head: button, shaft and collar beside the head, and on its face a bushing, the post and its windings.
  function tuner(x: number, y: number, side: number, edge: number, face: number, string: number): void {
    const size = bass ? 1.32 : 1,
      out = edge + side * 0.13 * size;
    plate((x + out) / 2, y, Math.abs(out - x), 0.042 * size, 0.246, MAT.metal, 0.05);
    disk(edge + side * 0.022, y, 0.036 * size, 0.268, MAT.metal, 0.09, 1.3);
    // A little wider than long, with the shallow waist that a thumb finds.
    const button = Array.from({ length: 40 }, (_, i): Point => {
      const t = (i * 2 * Math.PI) / 40,
        waist = 1 - 0.1 * Math.cos(t) ** 6;
      return [out + side * 0.062 * size + 0.082 * size * Math.cos(t), y + 0.112 * size * waist * Math.sign(Math.sin(t)) * Math.abs(Math.sin(t)) ** 0.82];
    });
    sheet(button, 0.2, 0.292, nylon ? MAT.binding : MAT.metal, 0.02 * size, 0.85);
    if (nylon) return;
    disk(x, y, 0.1 * size, face + 0.012, MAT.metal, 0.014);
    solid(Array.from({ length: 6 }, (_, i): Point => [x + 0.079 * size * Math.cos((i * Math.PI) / 3), y + 0.079 * size * Math.sin((i * Math.PI) / 3)]), face, face + 0.034, MAT.metal, 0.12);
    disk(x, y, 0.047 * size, face + 0.15, MAT.metal, 0.13);
    // Wound strings need three turns and plain ones more, but thinner.
    for (let turn = 0; turn < 3; turn++) disk(x, y, 0.047 * size + 1.7 * gauge(string), face + 0.062 + turn * 2 * gauge(string), MAT.metal, 1.7 * gauge(string));
    plate(x, y, 0.09 * size, 0.017 * size, face + 0.152, MAT.dark, 0.006, 0.5);
  }

  // Shape the head, lay its face, and bring every string to its post.
  function head(): void {
    const profile = smooth(HEADS[id], 9).map(([x, y]): Point => [x, nut + y]);
    const face = inline ? 0.306 : 0.332;
    sheet(profile, 0.075, 0.306, MAT.neck, 0.03);
    if (!inline && id !== 'junior') {
      // Bound heads show a cream line round a black or rosewood face.
      if (bound) sheet(inset(profile, 0.006), 0.3, 0.326, MAT.binding, 0.01);
      sheet(inset(profile, bound ? 0.026 : 0.012), 0.3, face, acoustic ? MAT.board : MAT.dark, 0.012);
    }
    // How far the head reaches on one side at a height, to put the machines at its edge.
    const edgeAt = (y: number, side: number) => {
      let reach = 0;
      for (const [i, [x, py]] of profile.entries()) {
        const [ax, ay] = profile.at(i - 1)!;
        if (py > y === ay > y) continue;
        const cut = ax + ((x - ax) * (y - ay)) / (py - ay);
        if (side * cut > side * reach) reach = cut;
      }
      return reach;
    };
    for (let i = 0; i < count; i++) {
      const side = inline || i < count / 2 ? -1 : 1,
        row = inline || i < count / 2 ? i : count - 1 - i;
      const y = nut + (inline ? (bass ? 0.42 + (row * 1.26) / (count - 1) : 0.33 + row * 0.258) : nylon ? 0.44 + row * 0.4 : 0.4 + row * 0.41);
      // In line, a post stands beside the straight path of its string. Three a side, the rows open a little.
      const x = inline ? atNut(i) - (bass ? 0.062 : 0.047) : nylon ? side * 0.2 : side * (0.232 + row * 0.022);
      tuner(x, y, side, edgeAt(y, side), face, i);
      if (nylon) {
        // The strings of a slotted head go down to rollers between its cheeks.
        rod([atNut(i), nut], [side * (0.17 + 0.03 * (row % 2)), y], 2 * gauge(i), 0.4, MAT.wire);
        continue;
      }
      rod([atNut(i), nut], [x - side * 0.047 * (bass ? 1.32 : 1), y], 2.2 * gauge(i), 0.425, MAT.wire);
    }
    if (nylon) {
      for (const side of [-1, 1]) {
        const slot = (half: number, from: number, to: number) =>
          Array.from({ length: 24 }, (_, i): Point => {
            const t = ((i + 0.5) * Math.PI) / 12;
            return [side * 0.2 + half * Math.cos(t), nut + (Math.sin(t) > 0 ? to : from) + half * Math.sin(t)];
          });
        sheet(slot(0.078, 0.36, 1.32), 0.31, 0.336, MAT.binding, 0.008);
        sheet(slot(0.068, 0.36, 1.32), 0.31, 0.338, MAT.recess, 0.004);
        for (let row = 0; row < 3; row++) {
          plate(side * 0.2, nut + 0.44 + row * 0.4, 0.134, 0.088, 0.356, MAT.binding, 0.02);
          plate(side * (0.17 + 0.03 * (row % 2)), nut + 0.44 + row * 0.4, 0.034, 0.096, 0.37, MAT.metal, 0.012);
        }
      }
    }
    if (inline) {
      // The rod is reached through a hole behind the nut, and a tree holds the two thinnest strings down.
      disk(0, nut + 0.105, 0.043, face + 0.003, MAT.recess);
      if (!bass) {
        plate((atNut(4) + atNut(5)) / 2, nut + 0.8, 0.13, 0.036, 0.444, MAT.metal, 0.026);
        disk((atNut(4) + atNut(5)) / 2, nut + 0.8, 0.022, 0.452, MAT.metal, 0.12);
      }
      return;
    }
    if (!acoustic) {
      // A small bell covers the end of the truss rod.
      const bell = smooth(mirrored([[0.092, 0.055], [0.088, 0.13], [0.062, 0.24], [0.028, 0.34], [0, 0.385]]), 6).map(([x, y]): Point => [x, nut + y]);
      sheet(bell, face - 0.004, face + 0.01, MAT.binding, 0.004);
      sheet(inset(bell, 0.011), face, face + 0.017, MAT.dark, 0.006);
      for (const y of [0.095, 0.3]) disk(0, nut + y, 0.013, face + 0.022, MAT.metal, 0.008);
    }
    if (id === 'junior' || nylon) return;
    // Lozenges of pearl, one to three of them.
    const inlay: Point[] = id === 'archtop' ? [[1.02, 0.72], [1.28, 1], [1.54, 0.72]] : id === 'dreadnought' ? [[1.46, 0.8]] : [[1.3, 1]];
    for (const [y, size] of inlay)
      sheet([[0, nut + y - 0.135 * size], [0.062 * size, nut + y], [0, nut + y + 0.135 * size], [-0.062 * size, nut + y]], face - 0.004, face + 0.004, MAT.pearl, 0.004);
  }

  // Sound ports lie in dark recesses inside the rosette or paired curved f-hole lips.
  function ports(): void {
    if (acoustic) {
      // Alternate fine purfling with a wider ornamental band.
      const rings = [MAT.dark, MAT.binding, MAT.brass, MAT.dark, MAT.pearl, MAT.dark, MAT.binding, MAT.recess];
      rings.forEach((mat, i) =>
        disk(0, 0.235, 0.537 - [0, 0.012, 0.027, 0.056, 0.068, 0.077, 0.088, 0.102][i]!, 0.332 + i * 0.004, mat, 0.012),
      );
      if (!nylon)
        solid(
          smooth([
            [0.56, 0.59],
            [0.85, 0.44],
            [0.91, 0.08],
            [0.78, -0.46],
            [0.47, -0.55],
            [0.32, -0.31],
            [0.54, -0.05],
            [0.6, 0.25],
          ]),
          0.27,
          0.35,
          MAT.guard,
        );
    } else if (hollow) {
      for (const sign of [-1, 1]) {
        // One long S that is widest in the middle, an eye at either end, and a nick on both sides for the bridge.
        const line = curve([[0.7, 0.37], [0.775, 0.485], [0.865, 0.4], [0.872, 0.17], [0.845, -0.13], [0.818, -0.43], [0.826, -0.66], [0.916, -0.745], [0.992, -0.63]], 9);
        const widths = line.map((_, i) => 0.026 + 0.058 * Math.sin((Math.PI * i) / (line.length - 1)) ** 1.6);
        const place = ([x, y]: Point): Point => [sign * x, y];
        sheet(ribbon(line, widths).map(place), 0.24, 0.318, MAT.recess, 0.002);
        for (const [eye, r] of [[line[0]!, 0.062], [line.at(-1)!, 0.072]] as const) disk(...place(eye), r, 0.319, MAT.recess);
        sheet([[0.775, -0.13], [0.845, -0.112], [0.915, -0.13], [0.845, -0.148]].map((p) => place(p as unknown as Point)), 0.3, 0.3185, MAT.recess, 0.002);
      }
    }
  }

  // Shape the scratchplate around the pickup routes and the treble cutaway.
  function guard(): void {
    if (acoustic || modern) return;
    // Each follows its body and stops short of what it must not cover.
    const shape: Point[] =
      id === 'doubleCut'
        ? [[-0.4, 0.855], [0.02, 0.862], [0.36, 0.85], [0.5, 0.815], [0.64, 0.89], [0.76, 1.08], [0.86, 1.12], [0.905, 0.93], [0.845, 0.56], [0.81, 0.15], [0.885, -0.25], [1, -0.62], [1.01, -0.92], [0.89, -1.08], [0.7, -1.04], [0.57, -0.86], [0.45, -0.66], [0.16, -0.59], [-0.34, -0.575], [-0.49, -0.48], [-0.55, -0.1], [-0.545, 0.42], [-0.5, 0.76]]
        : slab
          ? [[-0.4, 0.93], [0.02, 0.94], [0.38, 0.93], [0.56, 0.92], [0.72, 1.04], [0.85, 1.11], [0.925, 0.93], [0.86, 0.56], [0.79, 0.2], [0.72, -0.06], [0.58, -0.17], [0.3, -0.195], [-0.36, -0.195], [-0.51, -0.13], [-0.585, 0.12], [-0.585, 0.52], [-0.52, 0.84]]
          : bass
            ? [[-0.32, 1.5], [-0.05, 1.52], [0.19, 1.5], [0.255, 1.34], [0.3, 1.1], [0.38, 0.985], [0.52, 0.975], [0.68, 1.11], [0.81, 1.38], [0.915, 1.4], [0.92, 1.05], [0.82, 0.62], [0.785, 0.2], [0.84, -0.2], [0.945, -0.6], [0.945, -0.93], [0.81, -1.08], [0.63, -0.98], [0.52, -0.74], [0.4, -0.52], [0.1, -0.44], [-0.36, -0.41], [-0.52, -0.28], [-0.575, 0.1], [-0.56, 0.7], [-0.47, 1.22], [-0.41, 1.44]]
            : [[0.31, 0.93], [0.5, 0.9], [0.63, 0.72], [0.74, 0.34], [0.76, -0.1], [0.72, -0.48], [0.58, -0.68], [0.45, -0.56], [0.34, -0.3], [0.315, 0.1], [0.31, 0.55]];
    const path = smooth(shape, 8);
    // Black shows between two layers of the laminate where the edge is cut at an angle.
    sheet(path, 0.23, 0.338, MAT.dark, 0.006);
    sheet(inset(path, 0.013), 0.3, 0.346, MAT.guard, 0.008);
    const screws: Point[] =
      id === 'doubleCut'
        ? [[-0.47, 0.72], [-0.51, 0.1], [-0.44, -0.5], [0.42, 0.79], [0.83, 1.03], [0.78, 0.35], [0.94, -0.78], [0.68, -0.98]]
        : slab
          ? [[-0.47, 0.84], [-0.54, 0.3], [-0.42, -0.13], [0.86, 0.98], [0.66, -0.06]]
          : bass
            ? [[-0.38, 1.36], [-0.52, 0.5], [-0.42, -0.34], [0.86, 1.31], [0.77, 0.4], [0.88, -0.78], [0.68, -0.96]]
            : [[0.42, 0.85], [0.6, -0.6]];
    for (const [x, y] of screws) {
      disk(x, y, 0.022, 0.35, MAT.metal, 0.01);
      plate(x, y, 0.028, 0.005, 0.352, MAT.dark, 0.004, 0.6);
    }
  }

  // Pole screws, pickup covers and mounting rings identify the electrical layout at a glance.
  function pickup(y: number, single: boolean, slope = 0, x = 0): void {
    // Dark soapbars and active covers sit directly against the body.
    const soap = id === 'junior',
      w = bass ? 0.404 : single ? 0.724 : 0.823;
    if (!single && !soap) {
      // A dark routed gap separates the polished cover from the mounting ring.
      plate(x, y, w + 0.133, 0.437, 0.366, modern ? MAT.dark : MAT.binding, 0.095);
      plate(x, y, w + 0.03, 0.362, 0.374, MAT.recess, 0.016);
      for (const dx of [-0.425, 0.425])
        for (const dy of [-0.178, 0.178]) disk(x + dx, y + dy, 0.017, 0.378, MAT.metal, 0.013);
    }
    // Distinguish exposed coils, dark covers and polished humbuckers.
    const cover = soap || modern || bass || (slab && slope) ? MAT.dark : single ? MAT.pearl : MAT.metal;
    plate(x, y, w, single ? 0.16 : 0.334, 0.413, cover, 0.091, slope);
    if (!modern)
      for (let i = 0; i < (bass ? 4 : 6); i++) {
        // Place the screws just proud of the cover so the highlights stay separate.
        const dx = (i - (bass ? 1.5 : 2.5)) * (bass ? 0.071 : 0.109);
        const poleY = y + dx * slope + (single || soap ? 0 : 0.094);
        disk(x + dx, poleY, 0.033, 0.417, MAT.dark, 0.007);
        disk(x + dx, poleY, 0.026, 0.424, MAT.metal, 0.012);
        if (!single) plate(x + dx, poleY, 0.036, 0.008, 0.427, MAT.dark, 0.004, 0.3 * ((i % 3) - 1));
      }
    if (!bass) for (const side of [-1, 1]) disk(x + side * (w / 2 - 0.035), y, 0.014, 0.424, MAT.dark);
  }

  // Build bridge assemblies, controls and sockets before laying the strings across them.
  function hardware(): void {
    if (acoustic) {
      plate(0, bridge - 0.072, 1.34, 0.283, 0.376, MAT.board, 0.078);
      plate(0, bridge, 0.689, 0.046, 0.454, MAT.binding, 0.081);
      for (let i = 0; i < count; i++) disk((i - 2.5) * 0.11, bridge - 0.145, 0.027, 0.405, MAT.binding);
      return;
    }
    if (bass) {
      pickup(0.26, true, 0, -0.181);
      pickup(0.075, true, 0, 0.181);
    } else if (inline && !modern) {
      if (slab) plate(0, -0.586, 0.855, 0.726, 0.36, MAT.metal, 0.062);
      pickup(0.591, true);
      if (!slab) pickup(0.108, true);
      pickup(-0.352, true, -0.19);
    } else {
      if (id !== 'junior') pickup(modern ? 0.37 : 0.548, false);
      if (id !== 'archtop') pickup(-0.287, false);
    }
    plate(0, bridge, inline ? 0.813 : 0.852, inline ? 0.29 : 0.126, 0.403, MAT.metal, 0.11);
    for (let i = 0; i < count; i++) {
      // Separate compensated saddles give each string its own anchor.
      const x = (i / (count - 1) - 0.5) * 0.56;
      plate(x, bridge + (i % 3) * 0.011, bass ? 0.128 : 0.077, inline ? 0.17 : 0.081, 0.447, MAT.metal, 0.049);
      disk(x, bridge - 0.044, 0.013, 0.456, MAT.dark, 0.01);
    }
    if (!inline) {
      // Extend the floating tailpiece further down a hollow body.
      const tail = id === 'archtop' ? -1.69 : -1.129;
      plate(0, tail, 0.847, 0.126, 0.412, MAT.metal, 0.137);
      for (let i = 0; i < 6; i++) rod([(i - 2.5) * 0.112, tail], [(i - 2.5) * 0.112, bridge], 0.013, 0.434);
      for (const x of [-0.353, 0.353]) disk(x, tail, 0.043, 0.427, MAT.metal);
    } else if (!slab && !bass) {
      // The arm hangs in the lane between the pickups and the knobs, with a tip to hold.
      const arm = curve([[0.33, bridge - 0.03], [0.45, bridge + 0.01], [0.492, bridge + 0.17], [0.488, -0.3], [0.47, 0.06]], 8);
      sheet(ribbon(arm, arm.map(() => 0.034)), 0.47, 0.502, MAT.metal, 0.012);
      const tip = curve([[0.473, 0.02], [0.462, 0.2], [0.452, 0.33]], 6);
      sheet(ribbon(tip, tip.map((_, i) => 0.058 + 0.014 * Math.sin((Math.PI * i) / (tip.length - 1)))), 0.462, 0.516, modern ? MAT.dark : MAT.binding, 0.02);
    }
    // A two- or four-knob cluster leaves a separate lane for the pickup selector.
    const knobs: Point[] = slab
      ? [
          [0.744, -0.66],
          [0.744, -1.02],
        ]
      : inline
      ? [
          [0.715, -0.42],
          [0.803, -0.832],
        ]
      : id === 'junior'
        ? [
            [0.716, -0.71],
            [0.852, -1.14],
          ]
        : [
            [0.541, -0.824],
            [0.894, -0.989],
            [0.478, -1.238],
            [0.831, -1.392],
          ];
    if (slab) plate(0.744, -0.74, 0.236, 1.02, 0.352, MAT.metal, 0.085);
    for (const [x, y] of knobs) {
      // Fluted skirts and indexed caps give the dial a legible setting.
      const color = inline ? (slab || bass ? MAT.metal : modern ? MAT.dark : MAT.pearl) : MAT.dial;
      disk(x, y, 0.127, 0.377, MAT.dark, 0.177);
      disk(x, y, 0.115, 0.455, color, 0.081);
      disk(x, y, 0.073, 0.465, inline ? color : MAT.brass, 0.011);
      plate(x + 0.012, y + 0.073, 0.011, 0.054, 0.47, MAT.dark, 0.006);
    }
    if (!bass && id !== 'junior') {
      if (inline) {
        // A blade in its slot, with a cap.
        const at = slab ? -0.36 : 0.02,
          x = slab ? 0.744 : 0.66;
        plate(x, at, 0.03, 0.27, 0.355, MAT.recess, 0.006);
        plate(x, at + 0.05, 0.062, 0.1, 0.45, modern || slab ? MAT.dark : MAT.pearl, 0.09);
      } else {
        disk(-0.649, 1.073, 0.137, 0.338, MAT.binding, 0.11);
        disk(-0.649, 1.073, 0.079, 0.373, MAT.metal, 0.042);
        disk(-0.606, 1.036, 0.047, 0.493, MAT.brass, 0.12);
      }
    }
    // Mount the socket flush to the curved surface, including on the flatter slab.
    const jack = crown(0.586, -1.614) + 0.029;
    disk(0.586, -1.614, 0.089, jack, MAT.metal, 0.082, 1.38);
    disk(0.586, -1.614, 0.047, jack + 0.007, MAT.recess);
  }

  // Tubes carry a fractional scale position and string number for GPU standing waves.
  function wires(): void {
    for (let i = 0; i < count; i++) {
      // Bass strings are heavier, with the largest gauge always on the left.
      const offset = i / (count - 1) - 0.5,
        radius = gauge(i);
      const from: Point = [offset * 0.56, bridge],
        to: Point = [offset * (nylon ? 0.42 : 0.35), nut];
      strings.push({ from, to, radius });
      // Stitch successive cross sections into a continuous string.
      let previous: number[] = [];
      for (let j = 0; j <= 72; j++) {
        // Rings along the speaking length make deformation smooth even at the pickup zoom.
        const t = j / 72,
          ring: number[] = [];
        for (let k = 0; k < 8; k++) {
          // An octagonal section is enough for a subpixel specular glint.
          const angle = (k * Math.PI) / 4,
            x = Math.cos(angle),
            z = Math.sin(angle);
          ring.push(
            vertex(
              from[0] + (to[0] - from[0]) * t + x * radius,
              bridge + (nut - bridge) * t,
              0.469 + z * radius,
              [x, 0, z],
              MAT.wire,
              t,
              i,
            ),
          );
        }
        if (previous.length) connect(previous, ring);
        previous = ring;
      }
    }
  }

  body();
  ports();
  guard();
  neck();
  head();
  hardware();
  wires();
  return finish(nut, frets);
}

// Build the remaining instruments in stage coordinates, with Y up and Z toward the player.
function stageMesh(model: ShowcaseModel): GuitarMesh {
  // Flat hardware uses the existing chamfers, while tubing and cones need arbitrary axes.
  const { positions, solid, sheet, plate, disk, rod, tube, shaft, tilt, finish } = meshBuilder();
  // A skirt, contrasting cap and white index make each dial readable from a distance.
  function knob(x: number, y: number, z: number, r: number): void {
    disk(x, y, r * 1.15, z + 0.036, MAT.recess, 0.042);
    disk(x, y, r, z + r, MAT.dark, r);
    disk(x, y, r * 0.73, z + r + 0.016, MAT.metal, 0.021);
    rod([x, y + r * 0.38], [x + r * 0.22, y + r * 0.92], r * 0.15, z + r + 0.025, MAT.pearl);
  }

  // Build separated natural keys and shorter raised accidentals, skipping the E–F and B–C gaps.
  function keys(count: number, width: number, y: number, z: number, pitch = 0): void {
    tilt(-Math.PI / 2 + pitch, y, z, () => {
      // Let a thin dark bedding show between individual key fronts.
      const step = width / count;
      plate(0, 0, width + 0.13, 0.93, 0, MAT.recess, 0.11);
      for (let i = 0; i < count; i++) {
        // Start an 88-key manual at A and smaller keyboards at C.
        const x = (i - (count - 1) / 2) * step;
        plate(x, 0, step * 0.963, 0.88, 0.1, MAT.pearl, 0.125);
        if (i + 1 < count && [0, 1, 3, 4, 5].includes((i + (count === 52 ? 5 : 0)) % 7))
          plate(x + step / 2, 0.157, step * 0.59, 0.552, 0.19, MAT.dark, 0.12);
      }
    });
  }

  // Give each keyboard its own cabinet, action, controls and support geometry.
  function keyboard(): void {
    if (model === 'grandPiano') {
      // A bowed bass rim and narrower treble tail follow the changing string lengths.
      const rim = smooth(
        [
          [-3, -1.56],
          [3, -1.56],
          [3, -0.48],
          [2.86, 0.69],
          [1.78, 1.45],
          [0.74, 2.68],
          [-0.16, 3.7],
          [-1.86, 3.96],
          [-2.87, 3.43],
          [-3, 1.87],
        ],
        7,
      );
      tilt(-Math.PI / 2, 0, -0.78, () => {
        solid(rim, -0.48, 0.26, MAT.lacquer, 0.015);
        solid(
          rim.map(([x, y]) => [x * 0.963, y * 0.963]),
          0.25,
          0.29,
          MAT.brass,
          0.008,
        );
        for (let i = 0; i < 39; i++) {
          // Fan strings across the exposed soundboard underneath the open lid.
          const x = -2.67 + i * 0.137;
          rod([x, -1.28], [x, Math.min(3.2, 2.1 - x * 0.69)], 0.017, 0.31, MAT.metal);
        }
      });
      tilt(-Math.PI / 2, 1.62, -0.78, () => solid(rim, 0, 0.11, MAT.lacquer, 0.012), -0.46);
      shaft([2.29, 0.29, 0.19], [2.29, 2.76, 0.19], 0.047, MAT.board);
      plate(0, -0.26, 6.07, 0.32, 1.82, MAT.dark, 1.23);
      keys(52, 5.68, -0.073, 1.31);
      for (const [x, z] of [
        [-2.7, 1.18],
        [2.7, 1.18],
        [-1.27, -4],
      ] as const) {
        shaft([x, -0.41, z], [x, -2.57, z], 0.19, MAT.dark, 0.077);
        shaft([x, -2.57, z], [x, -2.72, z], 0.085, MAT.brass);
      }
      for (const x of [-0.24, 0.24]) shaft([x, -0.36, 0.9], [x, -2.27, 0.9], 0.044, MAT.dark);
      plate(0, -2.28, 0.72, 0.15, 1.06, MAT.dark, 0.31);
      for (const x of [-0.19, 0, 0.19]) shaft([x, -2.31, 1], [x, -2.36, 1.53], 0.063, MAT.brass);
      return;
    }
    // The console has two stepped manuals, a drawbar rail and a foot-operated swell pedal.
    if (model === 'organ') {
      plate(0, 0.54, 5.8, 1.72, -0.22, MAT.neck, 1.09);
      for (const x of [-2.79, 2.79]) {
        plate(x, -0.48, 0.25, 3.8, 0.87, MAT.neck, 2.18);
        plate(x, -2.34, 0.34, 0.19, 1.16, MAT.board, 2.5);
      }
      plate(0, 0.06, 5.52, 0.22, 1.23, MAT.board, 1.5);
      keys(36, 5.15, 0.17, 0.73);
      keys(36, 5.15, 0.56, 0.21);
      plate(0, 1.02, 5.36, 0.41, 0.06, MAT.dark, 0.39);
      for (let i = 0; i < 27; i++) {
        // Vary the drawbar extension across the three nine-stop registrations.
        const x = (i - 13) * 0.18,
          z = 0.22 + ((i * 7) % 5) * 0.052;
        plate(x, 1.03, 0.052, 0.068, z, MAT.metal, z);
        plate(x, 1.03, 0.139, 0.15, z + 0.055, i % 9 < 2 ? MAT.dial : i % 3 ? MAT.pearl : MAT.dark, 0.105);
      }
      plate(0, -2.24, 5.45, 0.18, 0.57, MAT.board, 1.48);
      tilt(-0.99, -2.04, 0.62, () => plate(0.48, 0, 0.56, 0.88, 0.07, MAT.dark, 0.16));
      return;
    }
    if (model === 'stagePiano') {
      // A wraparound chrome seam separates the flat cover from the tine action.
      plate(0, 0.52, 6.8, 0.88, 0.31, MAT.dark, 1.64);
      plate(0, 0.27, 6.86, 0.055, 0.34, MAT.metal, 1.71);
      plate(0, 0.46, 6.54, 0.31, 0.37, MAT.lacquer, 0.08);
      plate(0, -0.09, 6.8, 0.32, 1.23, MAT.dark, 2.56);
      keys(52, 6.21, 0.16, 0.79, 0.095);
      for (const x of [-2.91, -2.54, -2.17]) knob(x, 0.468, 0.38, 0.104);
      for (const x of [-3, 3])
        for (const z of [-0.96, 0.93]) {
          shaft([x, -0.23, z], [x * 1.08, -2.64, z * 1.33], 0.065, MAT.metal, 0.039);
          shaft([x * 1.08, -2.64, z * 1.33], [x * 1.08, -2.76, z * 1.33], 0.052, MAT.dark);
        }
      return;
    }
    // An angled control bank and wooden cheeks frame a compact four-octave poly synth.
    plate(0, -0.26, 5.58, 0.36, 1.09, MAT.dark, 2.26);
    keys(29, 4.49, -0.06, 0.57);
    for (const x of [-2.67, 2.67]) plate(x, 0, 0.23, 0.74, 1.1, MAT.neck, 2.29);
    tilt(-0.99, 0.29, -0.52, () => {
      plate(0, 0, 5.13, 1.32, 0, MAT.lacquer, 0.3);
      for (let j = 0; j < 3; j++)
        for (let i = 0; i < 14; i++) {
          // Leave channels between oscillator, filter and envelope banks.
          const x = (i - 6.5) * 0.34,
            y = (j - 1) * 0.374;
          if (i === 6 || i === 10) continue;
          if (i < 9) knob(x, y, 0.01, 0.096);
          else {
            plate(x, y, 0.035, 0.3, 0.018, MAT.recess);
            plate(x, y + 0.077 * Math.cos(i + j), 0.152, 0.065, 0.082, MAT.pearl, 0.07);
          }
        }
    });
    for (const x of [-2.39, 2.39]) shaft([x - 0.078, 0, 0.58], [x + 0.078, 0, 0.58], 0.236, MAT.board);
  }

  // Turn a shell, skins, hoops and eight tension rods as one assembly for both vertical and horizontal drums.
  function drum(x: number, y: number, z: number, r: number, depth: number, kick = false): void {
    tilt(kick ? 0 : -1.39, y, z, () => {
      // Separate the two hoops from the tensioned skins so both edges catch light.
      const h = depth / 2;
      disk(x, 0, r, h, MAT.lacquer, depth);
      for (const side of [-1, 1]) {
        disk(x, 0, r + 0.033, side * h + 0.039, MAT.metal, 0.078);
        disk(x, 0, r - 0.03, side * h + (side > 0 ? 0.048 : -0.04), kick ? MAT.dark : MAT.pearl, 0.008);
      }
      for (let i = 0; i < 8; i++) {
        // Put a chromed lug on either end of each tie rod.
        const a = (i * Math.PI) / 4,
          u = x + (r + 0.026) * Math.cos(a),
          v = (r + 0.026) * Math.sin(a);
        disk(u, v, 0.023, h + 0.053, MAT.metal, depth + 0.106);
        disk(u, v, 0.04, h + 0.061, MAT.metal, 0.049);
      }
      if (kick) disk(x + 0.38, -0.44, 0.18, h + 0.06, MAT.recess);
    });
  }

  // Splayed feet keep each cymbal and snare anchored independently on the stage.
  function stand(x: number, y: number, z: number): void {
    shaft([x, -1.37, z], [x, y, z], 0.031);
    shaft([x, -1.38, z], [x, -0.74, z], 0.051);
    for (let i = 0; i < 3; i++) {
      // Stagger the front foot to reveal the other two from the default view.
      const t = (i * 2 * Math.PI) / 3 + 0.43;
      shaft([x, -1.1, z], [x + 0.49 * Math.cos(t), -1.62, z + 0.49 * Math.sin(t)], 0.026);
    }
  }

  // Offset the floor tom and snare to keep the kick and rack hardware visible.
  function kit(): void {
    drum(0, -0.58, 0, 1, 1.27, true);
    for (const side of [-1, 1]) {
      shaft([side * 0.77, -0.94, 0.47], [side * 1.12, -1.62, 0.72], 0.034);
      shaft([0, 0.32, 0], [side * 0.56, 0.68, 0], 0.055);
      drum(side * 0.59, 0.81, -0.08, side < 0 ? 0.47 : 0.54, 0.62);
    }
    drum(-1.29, -0.04, 0.81, 0.56, 0.34);
    stand(-1.29, -0.19, 0.81);
    drum(1.48, -0.49, 0.22, 0.67, 1.02);
    for (const x of [0.93, 2.03]) shaft([x, -0.83, 0.22], [x * 1.08, -1.62, 0.33], 0.035);
    for (const [x, y, z, r] of [
      [-2.13, 0.77, 0.32, 0.52],
      [-1.68, 1.75, -0.66, 0.79],
      [1.62, 1.48, -0.73, 0.99],
    ] as const) {
      // Shape a shallow cymbal bow, raised central bell, felt washer and spindle.
      stand(x, y + 0.21, z);
      for (const h of r < 0.6 ? [y, y - 0.085] : [y]) {
        tube(
          [
            [x, h, z, r],
            [x, h + 0.018, z, r],
            [x, h + 0.084, z, r * 0.29],
            [x, h + 0.16, z, 0.102],
            [x, h + 0.168, z, 0.056],
          ],
          MAT.brass,
          64,
        );
      }
      shaft([x, y + 0.16, z], [x, y + 0.196, z], 0.064, MAT.dark);
    }
  }

  // Return down the inside of the flare so the bell has a rolled lip and an open, shaded throat.
  function bell(x: number, y: number, r: number, horizontal: boolean): void {
    // Reflect the return profile across the rim and reverse normals along the inner wall.
    const path: Section[] = [];
    for (const [length, width] of curve([
      [0, 0.27],
      [0.52, 0.32],
      [0.98, 0.44],
      [1.29, 0.64],
      [1.43, 0.89],
      [1.46, 1],
      [1.51, 1.01],
      [1.53, 0.96],
      [1.46, 0.86],
      [1.35, 0.64],
      [1.03, 0.42],
      [0.55, 0.29],
      [0.11, 0.24],
    ], 5)) {
      path.push([x + (horizontal ? length * r : 0), y + (horizontal ? 0 : length * r), 0, width * r]);
    }
    tube(path, MAT.brass, 64, false);
  }

  // Round brass bends with two corner cuts, preserving the end rings where each pipe meets its bell.
  function pipe(path: Section[]): void {
    for (let pass = 0; pass < 2; pass++) {
      // Interpolate the bore diameter with the centerline to avoid steps between bends.
      const rounded = [path[0]!];
      for (let i = 1; i < path.length; i++) {
        // Place the new rings one quarter and three quarters along each segment.
        const a = path[i - 1]!,
          b = path[i]!;
        for (const t of [0.25, 0.75])
          rounded.push([
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
            a[3] + t * (b[3] - a[3]),
          ]);
      }
      path = [...rounded, path[path.length - 1]!];
    }
    tube(path, MAT.brass, 32);
  }

  // Form a continuous leadpipe and tuning loop around three piston casings.
  function trumpet(muted: boolean): void {
    pipe([
      [-2.52, 0.18, 0.26, 0.076],
      [0.94, 0.18, 0.26, 0.084],
      [1.17, 0.13, 0.26, 0.085],
      [1.27, -0.08, 0.26, 0.085],
      [1.17, -0.31, 0.26, 0.085],
      [0.96, -0.37, 0.26, 0.085],
      [-1.24, -0.37, 0, 0.11],
      [-1.52, -0.24, 0, 0.11],
      [-1.6, 0.03, 0, 0.11],
      [-1.51, 0.33, 0, 0.11],
      [-1.25, 0.49, 0, 0.12],
      [0.74, 0.49, 0, 0.13],
      [1.51, 0.49, 0, 0.194],
    ]);
    bell(1.49, 0.49, 0.72, true);
    tube(
      [
        [-2.87, 0.18, 0.26, 0.156],
        [-2.77, 0.18, 0.26, 0.143],
        [-2.64, 0.18, 0.26, 0.06],
        [-2.49, 0.18, 0.26, 0.066],
      ],
      MAT.metal,
      32,
    );
    for (const x of [-0.45, -0.12, 0.21]) {
      shaft([x, -0.64, 0.14], [x, 0.64, 0.14], 0.126, MAT.brass);
      shaft([x, 0.64, 0.14], [x, 0.89, 0.14], 0.046);
      for (const y of [-0.64, 0.63, 0.88]) shaft([x, y, 0.14], [x, y + 0.057, 0.14], 0.139);
      shaft([x, 0.936, 0.14], [x, 0.96, 0.14], 0.096, MAT.pearl);
    }
    for (const x of [-0.86, 0.67]) shaft([x, -0.35, 0.2], [x, 0.49, 0], 0.035, MAT.brass);
    // Finger hook, and the rings that hold the slides still.
    tube(Array.from({ length: 15 }, (_, i): Section => [0.5 + 0.13 * Math.cos((i * Math.PI) / 9 - 0.6), 0.3 + 0.13 * Math.sin((i * Math.PI) / 9 - 0.6), 0.3, 0.022]), MAT.brass, 10);
    for (const x of [-1.1, 0.86, 1.02]) tube([[x - 0.03, -0.37, 0.24, 0.1], [x, -0.37, 0.24, 0.108], [x + 0.03, -0.37, 0.24, 0.1]], MAT.metal, 24);
    if (!muted) return;
    // An aluminium bulb held in the bell by a ring of cork, with a hole where its stem was.
    tube([[2.06, 0.49, 0, 0.3], [2.12, 0.49, 0, 0.375], [2.36, 0.49, 0, 0.45], [2.4, 0.49, 0, 0.42]], MAT.neck, 48);
    tube([[2.38, 0.49, 0, 0.405], [2.56, 0.49, 0, 0.43], [2.74, 0.49, 0, 0.505], [2.9, 0.49, 0, 0.53], [3.04, 0.49, 0, 0.515], [3.13, 0.49, 0, 0.44], [3.165, 0.49, 0, 0.3], [3.17, 0.49, 0, 0.17]], MAT.metal, 64);
    tube([[3.165, 0.49, 0, 0.15], [3.176, 0.49, 0, 0.15]], MAT.recess, 40);
    tube([[2.83, 0.49, 0, 0.525], [2.87, 0.49, 0, 0.545], [2.91, 0.49, 0, 0.532]], MAT.metal, 64);
  }

  // Sweep the crook, conical bore and U-bow continuously before adding the bell and coupled keywork.
  function sax(): void {
    pipe([
      [-1.05, 2.52, 0, 0.075],
      [-0.66, 2.72, 0, 0.086],
      [-0.3, 2.62, 0, 0.094],
      [-0.14, 2.29, 0, 0.106],
      [-0.24, 1.91, 0, 0.116],
      [-0.57, -1.41, 0, 0.24],
      [-0.53, -1.83, 0, 0.265],
      [-0.35, -2.08, 0, 0.27],
      [-0.03, -2.19, 0, 0.27],
      [0.32, -2.08, 0, 0.275],
      [0.56, -1.77, 0, 0.28],
      [0.63, -1.39, 0, 0.284],
    ]);
    // Continue the last section into a wider throat.
    shaft([0.63, -1.4, 0], [0.63, -0.65, 0], 0.284, MAT.brass, 0.21);
    bell(0.63, -0.68, 0.77, false);
    // Mouthpiece, ligature and the collar that holds the neck.
    tube([[-1.02, 2.535, 0, 0.1], [-1.1, 2.5, 0, 0.122], [-1.34, 2.395, 0, 0.115], [-1.5, 2.325, 0, 0.075], [-1.63, 2.268, 0, 0.026]], MAT.dark, 32);
    for (const [x, y] of [[-1.15, 2.478], [-1.26, 2.43]] as const) {
      tube([[x + 0.03, y + 0.013, 0, 0.122], [x, y, 0, 0.132], [x - 0.03, y - 0.013, 0, 0.12]], MAT.brass, 32);
      shaft([x + 0.05, y - 0.12, 0.02], [x + 0.05, y - 0.12, 0.13], 0.02, MAT.brass);
    }
    tube([[-0.19, 2.1, 0, 0.12], [-0.2, 2.06, 0, 0.152], [-0.222, 1.94, 0, 0.155], [-0.23, 1.9, 0, 0.13]], MAT.brass, 40);
    shaft([-0.32, 1.99, 0.09], [-0.1, 2.01, 0.16], 0.026, MAT.brass);
    pipe([[-0.56, 2.8, 0.03, 0.02], [-0.34, 2.83, 0.05, 0.022], [-0.06, 2.66, 0.08, 0.022], [0.03, 2.42, 0.1, 0.022], [0.0, 2.2, 0.1, 0.02]]);

    // The body leans a little and widens on its way down, and everything on it follows.
    const middle = (y: number) => -0.24 + (y - 1.91) * 0.0994;
    const wide = (y: number) => 0.116 + (1.91 - y) * 0.0374;
    const cup = (x: number, y: number, r: number, z: number) => {
      disk(x, y, r * 0.95, z, MAT.neck, 0.035);
      sheet(oval(x, y, r, r), z - 0.004, z + 0.052, MAT.brass, 0.02, 0.42);
      disk(x, y, r * 0.3, z + 0.071, MAT.brass, 0.014);
    };
    const guard = (x: number, y: number, r: number, z: number) => {
      tube(Array.from({ length: 41 }, (_, i): Section => [x + r * 1.1 * Math.cos((i * Math.PI) / 20), y + r * 1.1 * Math.sin((i * Math.PI) / 20), z + 0.13, 0.017]), MAT.brass, 10);
      for (const turn of [0.5, 2.6, 4.7]) shaft([x + r * 1.1 * Math.cos(turn), y + r * 1.1 * Math.sin(turn), z - 0.12], [x + r * 1.1 * Math.cos(turn), y + r * 1.1 * Math.sin(turn), z + 0.13], 0.017, MAT.brass);
    };
    // Cups over the holes grow towards the bow. The six with pearls are for the fingers.
    const stack: [y: number, r: number, pearl: boolean][] = [[1.42, 0.075, false], [1.17, 0.088, true], [0.9, 0.098, true], [0.61, 0.108, false], [0.33, 0.112, true], [-0.03, 0.125, false], [-0.35, 0.132, true], [-0.69, 0.142, true], [-1.05, 0.152, true]];
    for (const [y, r, pearl] of stack) {
      const x = middle(y),
        z = wide(y) + 0.035;
      shaft([x + r * 0.6, y, z + 0.03], [x + wide(y) + 0.09, y + 0.02, 0.13], 0.018, MAT.brass);
      cup(x, y, r, z);
      if (pearl) {
        disk(x - r * 0.15, y, 0.062, z + 0.1, MAT.brass, 0.05);
        disk(x - r * 0.15, y, 0.05, z + 0.108, MAT.pearl, 0.02);
      }
    }
    // Rods beside the body turn between small posts.
    for (const [side, out, from, to, z] of [[1, 0.09, 1.5, -1.2, 0.13], [1, 0.155, 0.75, -1.3, 0.05], [-1, 0.075, 1.25, -0.2, 0.08]] as const) {
      const at = (y: number) => middle(y) + side * (wide(y) + out);
      shaft([at(from), from, z], [at(to), to, z], 0.021, MAT.brass);
      for (let i = 0; i < 5; i++) {
        const y = from + ((to - from) * i) / 4;
        shaft([middle(y) + side * wide(y) * 0.8, y, z * 0.6], [at(y), y, z], 0.018, MAT.brass);
        disk(at(y), y, 0.034, z + 0.034, MAT.brass, 0.066);
      }
    }
    // Palm keys for the left hand, side keys for the right, each on an arm of its own.
    for (const [y, turn] of [[1.62, 0.5], [1.44, 0.42], [1.25, 0.34]] as const) {
      shaft([middle(y) - wide(y) * 0.6, y - 0.03, 0.1], [middle(y) - wide(y) - 0.09, y, 0.11], 0.018, MAT.brass);
      sheet(oval(middle(y) - wide(y) - 0.13, y, 0.115, 0.048).map(([x, v]): Point => [x, v + (x - middle(y)) * -turn * 0.35]), 0.09, 0.15, MAT.brass, 0.016, 0.4);
    }
    for (const y of [-0.12, -0.31, -0.5]) {
      plate(middle(y) + wide(y) + 0.235, y, 0.085, 0.165, 0.13, MAT.brass, 0.035);
      shaft([middle(y) + wide(y) + 0.155, y, 0.07], [middle(y) + wide(y) + 0.23, y, 0.11], 0.016, MAT.brass);
    }
    // The lowest notes have the widest cups, on the bow and on the bell, each under a guard.
    for (const [x, y, r, z] of [[-0.545, -1.55, 0.17, 0.285], [-0.2, -2.07, 0.19, 0.305], [0.625, -1.42, 0.2, 0.315], [0.63, -0.93, 0.205, 0.27]] as const) {
      cup(x, y, r, z);
      guard(x, y, r, z);
    }
    shaft([-0.28, -0.62, 0.05], [0.42, -0.58, 0], 0.03, MAT.brass);
    tube(Array.from({ length: 25 }, (_, i): Section => [0.07 + 0.095 * Math.cos((i * Math.PI) / 12), -0.6 + 0.095 * Math.sin((i * Math.PI) / 12), 0.03, 0.024]), MAT.brass, 10);
    // Two rings where bow, body and bell are joined.
    for (const [x, y, r] of [[-0.569, -1.38, 0.262], [0.63, -1.36, 0.302]] as const) tube([[x, y - 0.035, 0, r - 0.012], [x, y - 0.02, 0, r], [x, y + 0.02, 0, r], [x, y + 0.035, 0, r - 0.012]], MAT.brass, 40);
  }

  // A sloping box with sixteen steps along its front edge, a row of dials for each voice, and one large one for the tempo.
  function drumMachine(): void {
    const wide = 5.2;
    tilt(-Math.PI / 2 + 0.16, 0, 0, () => {
      plate(0, 0, wide, 3.1, 0, MAT.dark, 0.62);
      plate(0, 0.02, wide - 0.14, 2.98, 0.028, MAT.back, 0.04);
      plate(0, 1.33, wide - 0.14, 0.26, 0.04, MAT.guard, 0.02);
      plate(0, -0.52, wide - 0.4, 0.022, 0.036, MAT.metal, 0.012);
      for (let i = 0; i < 16; i++) {
        const x = (i - 7.5) * 0.297;
        // Every group of four has its own colour, so that the beat can be seen.
        plate(x, -1.08, 0.245, 0.5, 0.036, MAT.recess, 0.02);
        plate(x, -1.08, 0.215, 0.46, 0.115, Math.floor(i / 4) % 2 ? MAT.pearl : MAT.dial, 0.1);
        disk(x, -0.7, 0.03, 0.055, i % 4 ? MAT.recess : MAT.dial, 0.03);
      }
      for (let i = 0; i < 11; i++) {
        const x = -0.93 + i * 0.305;
        for (let k = 0; k < 3; k++) if (k < 2 || i % 3) knob(x, 1.0 - k * 0.4, 0.03, 0.082);
        plate(x, -0.33, 0.13, 0.035, 0.036, MAT.pearl, 0.01);
      }
      disk(-1.95, 0.62, 0.43, 0.034, MAT.recess, 0.01);
      knob(-1.95, 0.62, 0.03, 0.31);
      for (let i = 0; i < 11; i++) {
        const turn = (i / 10 - 0.5) * 4.7;
        rod([-1.95 + 0.4 * Math.sin(turn), 0.62 + 0.4 * Math.cos(turn)], [-1.95 + 0.47 * Math.sin(turn), 0.62 + 0.47 * Math.cos(turn)], 0.016, 0.037, MAT.pearl);
      }
      plate(-2.13, -0.2, 0.42, 0.24, 0.11, MAT.pearl, 0.1);
      plate(-1.62, -0.2, 0.42, 0.24, 0.11, MAT.dark, 0.1);
      for (const x of [-2.3, 2.3]) for (const v of [-1.35, 1.35]) disk(x, v, 0.12, -0.6, MAT.dark, 0.12);
    });
  }

  // Frame a single speaker cone, a pair, or two columns of them inside the same bound cabinet shell.
  function cabinet(): void {
    const head = model === 'ampHead',
      combo = model === 'cabCombo',
      pair = model === 'cab2x12',
      tall = model === 'cab8x10',
      w = head ? 5.48 : combo ? 3.2 : pair ? 4.95 : 4.71,
      h = head ? 2.14 : combo ? 3.15 : pair ? 3.05 : tall ? 8.75 : 4.63;
    plate(0, 0, w, h, 0.5, MAT.lacquer, head ? 1.73 : combo ? 1.65 : pair ? 1.85 : 2.38);
    plate(0, 0, w - 0.21, h - 0.21, 0.525, MAT.binding, 0.045);
    plate(0, 0, w - 0.27, h - 0.27, 0.55, MAT.recess, 0.055);
    for (const side of [-1, 1]) {
      plate(side * (w / 2 - 0.31), -h / 2 - 0.052, 0.34, 0.15, 0.29, MAT.dark, 1.13);
      plate(side * (w / 2 - 0.074), 0, 0.148, h, 0.83, MAT.side, 0.37);
      plate(0, side * (h / 2 - 0.071), w, 0.142, 0.83, MAT.side, 0.37);
    }
    if (head) {
      for (let i = 0; i < 18; i++) plate(0, 0.023 + i * 0.047, w - 0.43, 0.015, 0.58, MAT.board);
      plate(0, -0.47, w - 0.46, 0.7, 0.604, MAT.metal, 0.06);
      for (let i = 0; i < 8; i++) knob(-1.68 + i * 0.48, -0.47, 0.61, 0.159);
      for (const x of [-2.29, -2.05]) disk(x, -0.47, 0.091, 0.62, MAT.recess);
      disk(2.14, -0.47, 0.149, 0.657, MAT.dark, 0.064);
      disk(2.14, -0.47, 0.11, 0.703, MAT.dial, 0.051);
      for (const x of [-0.88, 0.88]) plate(x, h / 2 + 0.048, 0.289, 0.126, -0.19, MAT.metal, 0.34);
      tube(
        [
          [-0.88, h / 2, -0.36, 0.08],
          [-0.74, h / 2 + 0.27, -0.36, 0.086],
          [0.74, h / 2 + 0.27, -0.36, 0.086],
          [0.88, h / 2, -0.36, 0.08],
        ],
        MAT.dark,
      );
    } else {
      const speakers: readonly [number, number][] = combo
        ? [[0, 0]]
        : pair
          ? [
              [-1.08, 0],
              [1.08, 0],
            ]
          : (tall ? [-3.09, -1.03, 1.03, 3.09] : [-1.03, 1.03]).flatMap((y): [number, number][] => [
              [-1.053, y],
              [1.053, y],
            ]);
      for (const [x, y] of speakers) {
        // Roll the surround forward, then taper the paper cone back toward a domed center.
        disk(x, y, 1, 0.586, MAT.board, 0.042);
        tube(
          [
            [x, y, 0.597, 0.33],
            [x, y, 0.691, 0.8],
          ],
          MAT.board,
          64,
          false,
        );
        tube(
          [
            [x, y, 0.59, 0.96],
            [x, y, 0.697, 0.91],
            [x, y, 0.745, 0.856],
            [x, y, 0.69, 0.8],
            [x, y, 0.588, 0.79],
          ],
          MAT.dark,
          64,
          false,
        );
        tube(
          [
            [x, y, 0.596, 0.339],
            [x, y, 0.706, 0.244],
            [x, y, 0.744, 0.109],
            [x, y, 0.75, 0.024],
          ],
          MAT.dark,
          64,
          false,
        );
        disk(x, y, 0.029, 0.752, MAT.dark);
        for (let i = 0; i < 8; i++)
          disk(
            x + 0.97 * Math.cos((i * Math.PI) / 4),
            y + 0.97 * Math.sin((i * Math.PI) / 4),
            0.024,
            0.61,
            MAT.metal,
          );
      }
    }
  }

  // Two reels, the heads between them, and the tape on its way past the rollers.
  function tapeMachine(): void {
    plate(0, 0, 5, 4.5, 0.3, MAT.lacquer, 1.3);
    plate(0, 0, 4.76, 4.26, 0.34, MAT.guard, 0.05);
    for (const x of [-1.17, 1.17]) {
      disk(x, 0.92, 1, 0.5, MAT.dark, 0.14);
      for (const z of [0.38, 0.54]) disk(x, 0.92, 1.07, z, MAT.metal, 0.03);
      // The tape shows through three windows.
      for (const turn of [0.35, 2.44, 4.54]) disk(x + 0.62 * Math.cos(turn), 0.92 + 0.62 * Math.sin(turn), 0.29, 0.548, MAT.dark, 0.01);
      disk(x, 0.92, 0.2, 0.66, MAT.dark, 0.12);
      disk(x, 0.92, 0.09, 0.7, MAT.metal, 0.05);
    }
    const path: Point[] = [[-2.1, 0.55], [-1.98, -0.42], [-0.8, -0.62], [0.8, -0.62], [1.98, -0.42], [2.1, 0.55]];
    path.slice(1).forEach((to, i) => rod(path[i]!, to, 0.05, 0.47, MAT.neck));
    for (const [x, y] of path.slice(1, -1)) disk(x, y + 0.13, 0.13, 0.6, MAT.metal, 0.26);
    plate(0, -0.44, 1.22, 0.62, 0.66, MAT.metal, 0.32);
    plate(0, -0.62, 0.98, 0.06, 0.675, MAT.dark, 0.02);
    for (const x of [-0.62, 0.62]) {
      plate(x, -1.5, 1, 0.66, 0.4, MAT.dark, 0.06);
      plate(x, -1.46, 0.86, 0.5, 0.415, MAT.pearl, 0.02);
      rod([x + 0.02, -1.67], [x - 0.22, -1.31], 0.025, 0.425, MAT.dark);
    }
    for (const x of [-1.95, -1.5, 1.5, 1.95]) knob(x, -1.5, 0.34, 0.15);
    for (const x of [-1.9, 1.9]) plate(x, -2.31, 0.5, 0.14, 0.1, MAT.dark, 0.9);
  }

  // The weighted foot of a table stand, up to the end of its neck.
  function foot(x: number, y: number, z = 0): void {
    tube([[x, y - 0.7, z, 0.85], [x, y - 0.57, z, 0.85], [x, y - 0.51, z, 0.22], [x, y, z, 0.18]], MAT.dark, 28);
  }

  // Build a cylindrical studio microphone with swivel yoke, body rings, and protective grille capsule.
  function condenserMic(tall: boolean): void {
    if (tall) {
      shaft([0, -4.1, 0], [0, -1.45, 0], 0.07);
      shaft([0, -5.1, 0], [0, -3.3, 0], 0.11, MAT.dark);
      for (const turn of [0.5, 2.6, 4.7]) shaft([0, -4.1, 0], [1.75 * Math.cos(turn), -5.2, 1.75 * Math.sin(turn)], 0.07, MAT.dark);
    } else foot(0, -1.45);
    // U-shaped yoke cradling the capsule barrel.
    for (const side of [-1, 1]) {
      shaft([0, -1.45, 0], [side * 0.72, -1.18, 0], 0.075, MAT.metal);
      shaft([side * 0.72, -1.18, 0], [side * 0.72, 0.25, 0], 0.068, MAT.metal);
      shaft([side * 0.55, 0.25, 0], [side * 0.79, 0.25, 0], 0.11, MAT.dark);
    }
    tube(
      [
        [0, -1.02, 0, 0.44],
        [0, 0.75, 0, 0.46],
        [0, 0.86, 0, 0.5],
        [0, 1.04, 0, 0.52],
      ],
      MAT.lacquer,
      32,
    );
    // Protective mesh headbasket and trim ring separating body and capsule.
    tube(
      [
        [0, 0.98, 0, 0.54],
        [0, 1.1, 0, 0.56],
        [0, 1.95, 0, 0.56],
        [0, 2.28, 0, 0.46],
        [0, 2.48, 0, 0.22],
      ],
      MAT.metal,
      32,
    );
    for (let i = 0; i < 6; i++) {
      tube(
        [
          [0, 1.15 + i * 0.16, 0, 0.568],
          [0, 1.19 + i * 0.16, 0, 0.568],
        ],
        MAT.dark,
        32,
        false,
      );
    }
    shaft([0, -0.35, 0.46], [0, -0.1, 0.48], 0.055, MAT.brass);
    disk(0, -0.62, 0.11, 0.47, MAT.dial, 0.04);
  }

  // A slim handle that leans in its clip and ends in a slotted grille.
  function dynamicMic(): void {
    const u = -0.75,
      v = Math.sqrt(1 - u * u);
    const at = (s: number, r: number): Section => [s * u, s * v, 0, r];
    const turned = (mat: number, ...path: [s: number, r: number][]) => tube(path.map(([s, r]) => at(s, r)), mat, 40);
    turned(MAT.metal, [-1.75, 0.2], [-1.7, 0.27], [-1.5, 0.28]);
    turned(MAT.lacquer, [-1.52, 0.29], [-1.46, 0.31], [1, 0.38], [1.14, 0.46], [1.72, 0.47]);
    turned(MAT.metal, [1.7, 0.485], [1.8, 0.485]);
    turned(MAT.recess, [1.78, 0.39], [2.34, 0.39]);
    for (let i = 0; i < 20; i++) {
      const across = 0.43 * Math.cos((i * Math.PI) / 10),
        deep = 0.43 * Math.sin((i * Math.PI) / 10);
      const slot = (s: number): Vector => [s * u + across * v, s * v - across * u, deep];
      shaft(slot(1.78), slot(2.34), 0.032, MAT.dark);
    }
    turned(MAT.dark, [2.3, 0.45], [2.34, 0.47], [2.42, 0.47], [2.48, 0.42]);
    turned(MAT.metal, [2.46, 0.36], [2.52, 0.34], [2.56, 0.24], [2.57, 0.08]);
    turned(MAT.dark, [-0.42, 0.4], [-0.38, 0.44], [0.38, 0.46], [0.42, 0.42]);
    shaft([0, 0, 0], [0, -0.74, 0], 0.15, MAT.dark);
    shaft([0, -0.62, -0.28], [0, -0.62, 0.3], 0.13);
    shaft([0, -2, 0], [0, -0.6, 0], 0.085);
    foot(0, -1.9);
  }

  // An open cage around the strip of foil that gives it its name.
  function ribbonMic(x: number, z: number): void {
    const turned = (mat: number, ...path: [y: number, r: number][]) => tube(path.map(([y, r]): Section => [x, y, z, r]), mat, 40);
    turned(MAT.metal, [-1.3, 0.18], [-1.25, 0.24], [-1, 0.25]);
    turned(MAT.lacquer, [-1.02, 0.36], [-0.94, 0.46], [0.82, 0.46], [0.88, 0.44]);
    turned(MAT.metal, [0.86, 0.47], [0.94, 0.47]);
    turned(MAT.recess, [0.92, 0.2], [2.62, 0.2]);
    for (const side of [-1, 1]) {
      shaft([x + side * 0.38, 0.92, z], [x + side * 0.38, 2.62, z], 0.075, MAT.lacquer);
      // The foil is folded all the way up.
      for (let i = 0; i < 17; i++) plate(x, 0.98 + i * 0.097, 0.19, 0.085, z + side * (0.225 + (i % 2) * 0.02), MAT.pearl, 0.02);
    }
    for (let i = 0; i < 8; i++) {
      tube(Array.from({ length: 41 }, (_, k): Section => [x + 0.45 * Math.cos((k * Math.PI) / 20), 1.08 + i * 0.2, z + 0.45 * Math.sin((k * Math.PI) / 20), 0.022]), MAT.metal, 8);
    }
    turned(MAT.lacquer, [2.6, 0.45], [2.64, 0.47], [2.92, 0.47], [3, 0.43], [3.02, 0.2]);
    shaft([x, -2, z], [x, -1.2, z], 0.085);
    foot(x, -1.9, z);
  }

  // Build a minimalist anodized DI / direct-bypass box with XLR sockets and active status LED.
  function directBox(): void {
    plate(0, 0, 3.2, 2.1, 0.24, MAT.lacquer, 1.18);
    plate(0, 0, 2.96, 1.86, 0.27, MAT.metal, 0.05);
    for (const x of [-1.28, 1.28]) for (const y of [-0.74, 0.74]) disk(x, y, 0.065, 0.3, MAT.dark, 0.06);
    // Dual recessed balanced connectors and a center ground-lift switch.
    for (const x of [-0.88, 0.88]) {
      disk(x, 0.1, 0.36, 0.31, MAT.dark, 0.08);
      for (const [dx, dy] of [
        [-0.12, 0.08],
        [0.12, 0.08],
        [0, -0.12],
      ] as const) {
        disk(x + dx, 0.1 + dy, 0.055, 0.39, MAT.brass, 0.04);
      }
    }
    plate(0, -0.45, 0.46, 0.22, 0.31, MAT.dark, 0.09);
    disk(0, 0.52, 0.095, 0.31, MAT.dial, 0.05);
    for (const x of [-1.3, 1.3]) plate(x, -1.09, 0.36, 0.14, -0.22, MAT.dark, 0.8);
  }

  // Angle the stompbox face toward the player and mount the footswitch square to the casting.
  function pedal(): void {
    plate(0, 0, 2.37, 4.03, 0.16, MAT.side, 0.85);
    tilt(0.105, 0, 0.22, () => {
      plate(0, 0, 2.34, 3.99, 0.22, MAT.lacquer, 0.49);
      plate(0, 0.98, 2.12, 1.55, 0.26, MAT.board, 0.06);
      for (const x of [-0.642, 0, 0.642]) knob(x, 1.14, 0.27, 0.251);
      for (const x of [-0.91, 0.91]) for (const y of [-1.74, 1.74]) disk(x, y, 0.044, 0.27, MAT.metal, 0.053);
      for (const [r, z, mat] of [
        [0.39, 0.27, MAT.dark],
        [0.32, 0.32, MAT.brass],
        [0.28, 0.44, MAT.metal],
        [0.165, 0.62, MAT.dark],
        [0.21, 0.73, MAT.metal],
      ] as const)
        disk(0, -1.06, r, z, mat, 0.19);
      disk(0, -0.154, 0.14, 0.276, MAT.metal, 0.071);
      disk(0, -0.154, 0.092, 0.318, MAT.dial, 0.047);
    });
    for (const x of [-1, 1]) shaft([x * 1.17, 0.36, -0.21], [x * 1.37, 0.36, -0.21], 0.17);
  }

  switch (model) {
    case 'drumKit':
      kit();
      break;
    case 'trumpet':
    case 'mutedTrumpet':
      trumpet(model === 'mutedTrumpet');
      break;
    case 'drumMachine':
      drumMachine();
      break;
    case 'saxophone':
      sax();
      break;
    case 'ampHead':
    case 'cabCombo':
    case 'cab2x12':
    case 'cabStack':
    case 'cab8x10':
      cabinet();
      break;
    case 'tapeMachine':
      tapeMachine();
      break;
    case 'studioMic':
    case 'roomMic':
      condenserMic(model === 'roomMic');
      break;
    case 'dynamicMic':
      dynamicMic();
      break;
    case 'ribbonMic':
      ribbonMic(0, 0);
      break;
    case 'micPair':
      dynamicMic();
      ribbonMic(1.65, -0.9);
      break;
    case 'signalDirect':
      directBox();
      break;
    case 'pedalFx':
      pedal();
      break;
    default:
      keyboard();
  }
  // Center the orbit on the actual case, including asymmetric bells and the grand piano tail.
  for (const axis of [0, 1, 2]) {
    // Use extrema instead of an average so dense hardware cannot pull the pivot to one side.
    let min = Infinity,
      max = -Infinity;
    for (let i = axis; i < positions.length; i += 3) {
      min = Math.min(min, positions[i]!);
      max = Math.max(max, positions[i]!);
    }
    for (let i = axis; i < positions.length; i += 3) positions[i] = positions[i]! - (min + max) / 2;
  }
  return finish();
}
