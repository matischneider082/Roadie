import type { Archetype } from './guitars';

export type Point = readonly [number, number];
type Vector = readonly [number, number, number];

// These numbers also index the material branches in the fragment shader.
export const MAT = {
  lacquer: 0,
  side: 1,
  binding: 2,
  neck: 3,
  board: 4,
  guard: 5,
  metal: 6,
  dark: 7,
  pearl: 8,
  recess: 9,
  brass: 10,
  wire: 11,
  dial: 12,
  back: 13,
} as const;

export interface Part {
  outline: Point[];
  bottom: number;
  top: number;
  material: number;
}

export interface StringPath {
  from: Point;
  to: Point;
  radius: number;
}

export interface GuitarMesh {
  positions: Float32Array;
  normals: Float32Array;
  uvs: Float32Array;
  materials: Uint8Array;
  indices: Uint32Array;
  parts: Part[];
  strings: StringPath[];
  nut: number;
  frets: number;
}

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
  return smooth(outlines[id], 7);
}

// Interpolate a closed profile without a seam where the first and last samples meet.
function smooth(points: Point[], samples = 4): Point[] {
  // Make the endpoint derivatives agree on both sides of every joint.
  const result: Point[] = [];
  for (let i = 0; i < points.length; i++) {
    // Wrap the four neighbours around the closed path.
    const a = points.at(i - 1)!,
      b = points[i]!,
      c = points[(i + 1) % points.length]!,
      d = points[(i + 2) % points.length]!;
    for (let j = 0; j < samples; j++) {
      // The same cubic is evaluated along both axes.
      const t = j / samples;
      // Evaluate one coordinate at a time with identical Catmull–Rom weights.
      const at = (k: 0 | 1) =>
        b[k] + 0.5 * t * (c[k] - a[k] + t * (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k] + t * (3 * (b[k] - c[k]) + d[k] - a[k])));
      result.push([at(0), at(1)]);
    }
  }
  return result;
}

// Index closed sections into a single draw call, retaining outlines for software painting.
export function buildGuitar(id: Archetype): GuitarMesh {
  // Separate attributes let small material indices stay byte-sized on the GPU.
  const positions: number[] = [],
    normals: number[] = [],
    uvs: number[] = [],
    materials: number[] = [],
    indices: number[] = [];
  const parts: Part[] = [],
    strings: StringPath[] = [];
  // Work in decimetres with the strings along +Y and the lacquer facing +Z.
  const bass = id === 'studioBass',
    nylon = id === 'classical',
    acoustic = nylon || id === 'dreadnought';
  const hollow = id === 'archtop' || id === 'semiHollow',
    slab = id === 'slabSingleCut',
    modern = id === 'superCut';
  const inline = slab || id === 'doubleCut' || modern || bass,
    bound = hollow || acoustic || id === 'singleCut';
  const nut = bass ? 7.72 : slab || modern || id === 'doubleCut' ? 5.76 : nylon ? 5.83 : 5.62;
  const bridge = -0.78,
    count = bass ? 4 : 6,
    frets = modern ? 24 : bass ? 20 : 22;
  const depth = acoustic ? 0.78 : id === 'archtop' ? 0.56 : hollow ? 0.36 : 0.24;
  const outline = bodyOutline(id);

  // Normalise here so even the curved bevels and tapered wire ends have unit normals.
  function vertex(x: number, y: number, z: number, normal: Vector, mat: number, u = x, v = y): number {
    // Store the length once for all three components.
    const length = Math.hypot(...normal);
    positions.push(x, y, z);
    normals.push(normal[0] / length, normal[1] / length, normal[2] / length);
    uvs.push(u, v);
    return materials.push(mat) - 1;
  }

  // Join equal-length loops to make closed sides and bevels without cracks.
  function connect(a: number[], b: number[]): void {
    for (let i = 0; i < a.length; i++) {
      // Wrap at the seam of the tube.
      const j = (i + 1) % a.length;
      indices.push(a[i]!, a[j]!, b[j]!, a[i]!, b[j]!, b[i]!);
    }
  }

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

  // Extrude star-shaped hardware profiles with a chamfer to catch the softboxes.
  function solid(path: Point[], bottom: number, top: number, mat: number, bevel = 0.08): void {
    // Use signed area so reflected shapes still have outward side normals.
    const n = path.length,
      cx = path.reduce((s, p) => s + p[0], 0) / n,
      cy = path.reduce((s, p) => s + p[1], 0) / n;
    const sign = Math.sign(path.reduce((sum, [x, y], i) => sum + path.at(i - 1)![0] * y - path.at(i - 1)![1] * x, 0));
    const cap = vertex(cx, cy, top, [0, 0, 1], mat),
      base = vertex(cx, cy, bottom, [0, 0, -1], mat);
    const low: number[] = [],
      high: number[] = [],
      lip: number[] = [];
    for (const [i, [x, y]] of path.entries()) {
      // Small annular highlights give round switches and pole screws a readable edge.
      const a = path.at(i - 1)!,
        b = path[(i + 1) % n]!;
      const nx = sign * (b[1] - a[1]),
        ny = sign * (a[0] - b[0]);
      low.push(vertex(x, y, bottom, [nx, ny, 0], mat));
      high.push(vertex(x, y, top - Math.min((top - bottom) * 0.3, 0.018), [nx, ny, Math.hypot(nx, ny) * 0.32], mat));
      // Crown the polished hardware so it reflects a band of the room across its face.
      const gloss = mat === MAT.metal || mat === MAT.brass || mat === MAT.dial ? 0.19 : 0;
      lip.push(vertex(x + (cx - x) * bevel, y + (cy - y) * bevel, top, [nx * gloss, ny * gloss, Math.hypot(nx, ny)], mat));
    }
    connect(low, high);
    connect(high, lip);
    for (let i = 0; i < n; i++) {
      // Close both faces for views from behind.
      const j = (i + 1) % n;
      indices.push(cap, lip[i]!, lip[j]!, base, low[j]!, low[i]!);
    }
    parts.push({ outline: path, bottom, top, material: mat });
  }

  // Rounded rectangles also serve as fret wires, blade slots and slanted saddles.
  function plate(x: number, y: number, w: number, h: number, z: number, mat: number, thick = 0.025, slope = 0): void {
    // Clip the corners to leave a slim polished edge.
    const a = w / 2,
      b = h / 2,
      r = Math.min(a, b, 0.11) * 0.32;
    const path: Point[] = [
      [-a + r, -b],
      [a - r, -b],
      [a, -b + r],
      [a, b - r],
      [a - r, b],
      [-a + r, b],
      [-a, b - r],
      [-a, -b + r],
    ];
    solid(
      path.map(([u, v]) => [x + u, y + v + slope * u]),
      z - thick,
      z,
      mat,
      0.035,
    );
  }

  // Lathed caps share one profile for buttons, jack sockets, rosettes and tuning posts.
  function disk(x: number, y: number, r: number, z: number, mat: number, thick = 0.022, aspect = 1): void {
    // Large circles get extra segments for close-ups.
    const segments = r > 0.2 ? 72 : r > 0.055 ? 24 : 12;
    solid(
      Array.from({ length: segments }, (_, i) => {
        // Convert each angular sample into an ellipse.
        const t = (i * 2 * Math.PI) / segments;
        return [x + r * Math.cos(t), y + r * aspect * Math.sin(t)];
      }),
      z - thick,
      z,
      mat,
      r > 0.2 ? 0.012 : 0.13,
    );
  }

  // Run a narrow rod between arbitrary points for the strings behind the nut and tailpiece.
  function rod(a: Point, b: Point, width: number, z: number, mat: number = MAT.metal): void {
    // Offset both ends perpendicular to the centre line.
    const scale = width / (2 * Math.hypot(b[0] - a[0], b[1] - a[1])),
      dx = (b[1] - a[1]) * scale,
      dy = (a[0] - b[0]) * scale;
    solid(
      [
        [a[0] + dx, a[1] + dy],
        [b[0] + dx, b[1] + dy],
        [b[0] - dx, b[1] - dy],
        [a[0] - dx, a[1] - dy],
      ],
      z - 0.009,
      z,
      mat,
      0.01,
    );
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
  }

  // Carve a distinct crown for each tuner layout, with ferrules and individual winding posts.
  function head(): void {
    // Inline machines need a longer bass-side rail than a three-a-side head.
    const crownPath: Point[] = inline
      ? [
          [-0.21, 0],
          [0.21, 0],
          [0.23, 0.17],
          [0.07, 0.52],
          [0.08, 1.04],
          [modern ? -0.22 : 0.13, 1.44],
          [-0.12, 1.6],
          [-0.39, 1.45],
          [-0.35, 0.37],
        ]
      : [
          [-0.21, 0],
          [0.21, 0],
          [0.35, 0.21],
          [0.32, 0.76],
          [0.38, 1.3],
          [0.27, 1.48],
          [0, nylon ? 1.57 : 1.4],
          [-0.27, 1.48],
          [-0.38, 1.3],
          [-0.32, 0.76],
          [-0.35, 0.21],
        ];
    // Give the slotted classical crown room for two rows of rollers.
    const profile = smooth(crownPath).map(([x, y]): Point => [x * (nylon ? 1.18 : 1), nut + y]);
    solid(profile, 0.085, 0.306, MAT.neck, 0.055);
    if (!inline || modern) solid(profile, 0.302, 0.329, acoustic ? MAT.neck : MAT.dark, 0.04);
    if (nylon) for (const side of [-1, 1]) plate(0.205 * side, nut + 0.74, 0.136, 1.04, 0.336, MAT.recess);
    if (!inline)
      solid(
        [
          [0, nut + 1.07],
          [0.084, nut + 1.21],
          [0, nut + 1.34],
          [-0.084, nut + 1.21],
        ],
        0.328,
        0.342,
        MAT.pearl,
      );
    for (let i = 0; i < count; i++) {
      // Mirrored rows keep the outside strings on the lowest tuning machines.
      const side = inline || i < 3 ? -1 : 1,
        row = inline || i < 3 ? i : 5 - i;
      const x = inline ? -0.235 + row * 0.01 : side * 0.218,
        y = nut + 0.248 + row * (inline ? 1.075 / (count - 1) : 0.342);
      const peg = side * (bass ? 0.545 : 0.47);
      plate((x + peg) / 2, y, Math.abs(peg - x), 0.043, 0.249, MAT.metal, 0.06);
      disk(peg, y, bass ? 0.103 : 0.072, 0.273, nylon ? MAT.binding : MAT.metal, 0.115, 1.22);
      disk(x, y, 0.085, 0.151, MAT.metal, 0.116);
      disk(x, y, 0.076, 0.357, MAT.metal, 0.056);
      disk(x, y, 0.046, 0.421, MAT.metal, 0.065);
      rod([(i / (count - 1) - 0.5) * (nylon ? 0.42 : 0.35), nut], [x, y], 0.012, 0.425);
      disk(x, y, 0.017, 0.433, MAT.dark, 0.009);
    }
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
        // Lay a curved ribbon along the top, with flared eyes at either end.
        const points: Point[] = [
          [0.88, 0.36],
          [0.94, 0.22],
          [0.96, 0.08],
          [0.9, -0.17],
          [0.93, -0.39],
          [1.08, -0.67],
          [1.06, -0.81],
        ];
        const path = points.map(([x, y]): Point => [sign * x, y]);
        for (let i = 1; i < path.length; i++) {
          // Overlap the ends slightly so no lacquer shows between segments.
          const a = path[i - 1]!,
            b = path[i]!;
          rod(a, b, i === 3 || i === 4 ? 0.078 : 0.047, 0.309, MAT.recess);
          disk(...b, 0.03, 0.311, MAT.recess);
        }
        for (const p of [path[0]!, path.at(-1)!]) disk(...p, 0.068, 0.315, MAT.recess);
        rod([sign * 0.79, -0.21], [sign * 1.01, -0.13], 0.026, 0.314, MAT.recess);
      }
    }
  }

  // Shape the scratchplate around the pickup routes and the treble cutaway.
  function guard(): void {
    if (acoustic || modern) return;
    // Each plate leaves the bridge and selector accessible.
    const shape: Point[] = inline
      ? [
          [-0.41, 0.87],
          [0.32, 0.86],
          [0.7, 0.72],
          [0.84, 1.12],
          [0.9, 0.5],
          [0.77, 0.08],
          [0.97, -0.59],
          [0.87, -1],
          [0.54, -0.85],
          [0.32, -0.53],
          [-0.4, -0.5],
          [-0.59, 0.11],
        ]
      : [
          [0.29, 0.92],
          [0.56, 0.82],
          [0.75, 0.17],
          [0.73, -0.49],
          [0.56, -0.71],
          [0.39, -0.4],
          [0.32, 0.05],
        ];
    solid(smooth(shape), 0.23, 0.344, MAT.guard, 0.018);
    for (const [x, y] of inline
      ? ([
          [-0.45, 0.52],
          [0.63, 0.58],
          [0.77, -0.67],
        ] as const)
      : ([
          [0.46, 0.73],
          [0.62, -0.45],
        ] as const))
      disk(x, y, 0.019, 0.36, MAT.metal);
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
      rod([0.358, bridge], [0.642, -0.195], 0.027, 0.481);
      rod([0.642, -0.195], [0.666, 0.045], 0.051, 0.485, modern ? MAT.dark : MAT.binding);
    }
    // A two- or four-knob cluster leaves a separate lane for the pickup selector.
    const knobs: Point[] = inline
      ? [
          [0.681, -0.42],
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
    if (slab || bass) plate(0.744, -0.67, 0.232, 1.04, 0.352, MAT.metal, 0.085);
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
        rod([0.719, -0.3], [0.668, 0.087], 0.032, 0.37, MAT.dark);
        plate(0.692, -0.116, 0.063, 0.119, 0.448, MAT.dark, 0.09);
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
        radius = (bass ? 0.017 : 0.0108) * (1 - (0.57 * i) / (count - 1));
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
  return {
    positions: new Float32Array(positions),
    normals: new Float32Array(normals),
    uvs: new Float32Array(uvs),
    materials: new Uint8Array(materials),
    indices: new Uint32Array(indices),
    parts,
    strings,
    nut,
    frets,
  };
}
