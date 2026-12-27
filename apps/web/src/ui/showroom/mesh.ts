/** What every model of the Showroom is built with: outlines, sheets, tubes and the buffers they end up in. */
export type Point = readonly [number, number];
export type Vector = readonly [number, number, number];
/** A ring of a tube: where its middle is, and how wide it is. */
export type Section = readonly [number, number, number, number];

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
  /** How far the model was moved to turn about its middle. What is painted on it stays where it was. */
  moved: Vector;
}

// Interpolate a closed profile without a seam where the first and last samples meet.
export function smooth(points: Point[], samples = 4): Point[] {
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
        b[k] +
        0.5 * t * (c[k] - a[k] + t * (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k] + t * (3 * (b[k] - c[k]) + d[k] - a[k])));
      result.push([at(0), at(1)]);
    }
  }
  return result;
}

// Sand a closed outline: a saw follows the draft, and a player's arm never meets its corners.
export function relax(points: Point[], passes: number): Point[] {
  let path = points;
  for (let pass = 0; pass < passes; pass++) {
    path = path.map(([x, y], i): Point => {
      const a = path.at(i - 1)!,
        b = path[(i + 1) % path.length]!;
      return [(a[0] + 2 * x + b[0]) / 4, (a[1] + 2 * y + b[1]) / 4];
    });
  }
  return path;
}

// Twice the area of a closed path, positive when it runs against the clock.
const turning = (path: Point[]) => path.reduce((sum, [x, y], i) => sum + path.at(i - 1)![0] * y - path.at(i - 1)![1] * x, 0);

// Move every point of a closed path inwards, along the middle of its two edges.
export function inset(path: Point[], by: number): Point[] {
  const sign = Math.sign(turning(path));
  return path.map(([x, y], i): Point => {
    const a = path.at(i - 1)!,
      b = path[(i + 1) % path.length]!;
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    return [x - (sign * by * (b[1] - a[1])) / length, y - (sign * by * (a[0] - b[0])) / length];
  });
}

// Cut a closed path into triangles by its ears, so that a headstock may hook and a scratchplate may bend.
export function triangles(path: Point[]): [number, number, number][] {
  const left = path.map((_, i) => i);
  if (turning(path) < 0) left.reverse();
  const cross = (a: Point, b: Point, c: Point) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
  const found: [number, number, number][] = [];
  while (left.length > 2) {
    const n = left.length;
    let ear = left.findIndex((_, i) => {
      const [a, b, c] = [left[(i + n - 1) % n]!, left[i]!, left[(i + 1) % n]!].map((at) => path[at]!) as [Point, Point, Point];
      if (cross(a, b, c) <= 1e-12) return false;
      return left.every((at) => {
        const p = path[at]!;
        return p === a || p === b || p === c || cross(a, b, p) < 0 || cross(b, c, p) < 0 || cross(c, a, p) < 0;
      });
    });
    // What is left of a straight run has no area, so any corner will do.
    if (ear < 0) ear = 0;
    found.push([left[(ear + n - 1) % n]!, left[ear]!, left[(ear + 1) % n]!]);
    left.splice(ear, 1);
  }
  return found;
}

// Follow an open centre line with a width for every point, as a carver does with an f-hole.
export function ribbon(line: Point[], widths: number[]): Point[] {
  const sides = line.map(([x, y], i): [Point, Point] => {
    const a = line[Math.max(0, i - 1)]!,
      b = line[Math.min(line.length - 1, i + 1)]!;
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1,
      half = widths[i]! / 2;
    const dx = (half * (b[1] - a[1])) / length,
      dy = (half * (a[0] - b[0])) / length;
    return [
      [x + dx, y + dy],
      [x - dx, y - dy],
    ];
  });
  return [...sides.map(([right]) => right), ...sides.map(([, wrong]) => wrong).reverse()];
}

// A round or oval outline.
export const oval = (x: number, y: number, rx: number, ry: number): Point[] =>
  Array.from({ length: 36 }, (_, i): Point => [x + rx * Math.cos((i * Math.PI) / 18), y + ry * Math.sin((i * Math.PI) / 18)]);

// The same curve as `smooth`, from the first point to the last.
export function curve(points: Point[], samples = 8): Point[] {
  const ends = [points[0]!, ...points, points.at(-1)!];
  const line: Point[] = [];
  for (let i = 1; i < ends.length - 2; i++) {
    const [a, b, c, d] = [ends[i - 1]!, ends[i]!, ends[i + 1]!, ends[i + 2]!];
    for (let j = 0; j < samples; j++) {
      const t = j / samples;
      const at = (k: 0 | 1) =>
        b[k] + 0.5 * t * (c[k] - a[k] + t * (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k] + t * (3 * (b[k] - c[k]) + d[k] - a[k])));
      line.push([at(0), at(1)]);
    }
  }
  return [...line, points.at(-1)!];
}

// Share the indexed buffers, bevels and material slots across every instrument family.
export function meshBuilder() {
  // Separate attributes let small material indices stay byte-sized on the GPU.
  const positions: number[] = [],
    normals: number[] = [],
    uvs: number[] = [],
    materials: number[] = [],
    indices: number[] = [];
  const parts: Part[] = [],
    strings: StringPath[] = [];
  // Normalise here so even the curved bevels and tapered wire ends have unit normals. A wire swings by its u, from 0 to 1
  // between saddle and nut, so one that is only drawn stays at 0.
  function vertex(x: number, y: number, z: number, normal: Vector, mat: number, u = mat === MAT.wire ? 0 : x, v = y): number {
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
      lip.push(
        vertex(x + (cx - x) * bevel, y + (cy - y) * bevel, top, [nx * gloss, ny * gloss, Math.hypot(nx, ny)], mat),
      );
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

  // Cut an outline of any shape from a flat sheet. The chamfer has one width all round, also in a hollow. With a `dome`,
  // for round things only, the face is a cushion that mirrors the room.
  function sheet(path: Point[], bottom: number, top: number, mat: number, rim = 0.018, dome = 0): void {
    const n = path.length,
      sign = Math.sign(turning(path)),
      inner = inset(path, rim);
    const loops = [0, 1, 2].map((): number[] => []);
    for (const [i, [x, y]] of path.entries()) {
      const a = path.at(i - 1)!,
        b = path[(i + 1) % n]!;
      const nx = sign * (b[1] - a[1]),
        ny = sign * (a[0] - b[0]),
        length = Math.hypot(nx, ny);
      loops[0]!.push(vertex(x, y, bottom, [nx, ny, 0], mat));
      loops[1]!.push(vertex(x, y, top - Math.min((top - bottom) * 0.45, rim), [nx, ny, length * 0.45], mat));
      const lean = dome || 0.12;
      loops[2]!.push(vertex(...inner[i]!, top, [nx * lean, ny * lean, length], mat));
    }
    connect(loops[0]!, loops[1]!);
    connect(loops[1]!, loops[2]!);
    for (const [a, b, c] of triangles(inner)) {
      if (!dome) indices.push(loops[2]![a]!, loops[2]![b]!, loops[2]![c]!);
      indices.push(loops[0]![a]!, loops[0]![c]!, loops[0]![b]!);
    }
    if (dome) {
      const middle = vertex(inner.reduce((sum, [x]) => sum + x, 0) / n, inner.reduce((sum, [, y]) => sum + y, 0) / n, top + dome * 0.03, [0, 0, 1], mat);
      for (let i = 0; i < n; i++) indices.push(middle, loops[2]![i]!, loops[2]![(i + 1) % n]!);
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

  // Sweep circular cross sections along a centerline, tilting normals to follow a changing radius.
  function tube(path: Section[], mat: number, sides = 16, capped = true): void {
    // Average the incident segment directions so bends have continuous highlights.
    let previous: number[] = [];
    for (const [i, [x, y, z, radius]] of path.entries()) {
      // Use the perpendicular in the XY plane and its cross product with the tangent as a moving basis.
      const a = path[Math.max(0, i - 1)]!,
        b = path[Math.min(i + 1, path.length - 1)]!;
      // Keep a fixed axis for open lathed profiles so returning along a bell or cone never twists its rings.
      const start = capped ? a : path[0]!,
        end = capped ? b : path[1]!;
      const dx = end[0] - start[0],
        dy = end[1] - start[1],
        dz = end[2] - start[2],
        length = Math.hypot(dx, dy, dz);
      const u = dx / length,
        v = dy / length,
        w = dz / length,
        flat = Math.hypot(u, v);
      const px = flat ? -v / flat : 1,
        py = flat ? u / flat : 0;
      const axial = (b[0] - a[0]) * u + (b[1] - a[1]) * v + (b[2] - a[2]) * w,
        radial = b[3] - a[3];
      const sign = i === 0 ? -1 : 1,
        cap = capped && (!i || i === path.length - 1);
      const ring: number[] = [],
        rim: number[] = [];
      for (let k = 0; k < sides; k++) {
        // Give flat end caps their own normals so a drum skin never looks spherical.
        const angle = (k * 2 * Math.PI) / sides,
          c = Math.cos(angle),
          s = Math.sin(angle);
        const nx = c * px - s * w * py,
          ny = c * py + s * w * px,
          nz = s * (u * py - v * px);
        const p: Vector = [x + radius * nx, y + radius * ny, z + radius * nz];
        ring.push(vertex(...p, [nx * axial - u * radial, ny * axial - v * radial, nz * axial - w * radial], mat));
        if (cap) rim.push(vertex(...p, [sign * u, sign * v, sign * w], mat));
      }
      if (previous.length) connect(previous, ring);
      if (cap) {
        // Reverse the first cap so both face outward.
        const center = vertex(x, y, z, [sign * u, sign * v, sign * w], mat);
        for (let k = 0; k < sides; k++) {
          // Close the last triangle back to the first rim vertex.
          const next = (k + 1) % sides;
          indices.push(center, rim[sign > 0 ? k : next]!, rim[sign > 0 ? next : k]!);
        }
      }
      previous = ring;
    }
  }

  // Use tapered cylinders for stands, valve pistons, legs and mounting posts.
  function shaft(a: Vector, b: Vector, r: number, mat: number = MAT.metal, end = r): void {
    tube(
      [
        [...a, r],
        [...b, end],
      ],
      mat,
      r > 0.17 ? 48 : 12,
    );
  }

  // Rotate a group of local parts together so each control stays perpendicular to its panel.
  function tilt(angle: number, y: number, z: number, draw: () => void, roll = 0): void {
    // Rotate around the local Y axis first for the grand piano's side hinge.
    const start = positions.length,
      c = Math.cos(angle),
      s = Math.sin(angle),
      a = Math.cos(roll),
      b = Math.sin(roll);
    draw();
    for (const data of [positions, normals]) {
      for (let i = start; i < data.length; i += 3) {
        // Translation applies only to points, while normals use the same orthogonal rotation.
        const x = data[i]!,
          v = data[i + 1]!,
          w = data[i + 2]!,
          depth = a * w - b * x;
        data[i] = a * x + b * w;
        data[i + 1] = c * v - s * depth + (data === positions ? y : 0);
        data[i + 2] = s * v + c * depth + (data === positions ? z : 0);
      }
    }
  }

  // Freeze the work buffers once for the GPU and software projection paths.
  function finish(nut = 0, frets = 0): GuitarMesh {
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
      moved: [0, 0, 0],
    };
  }
  return { positions, normals, materials, indices, parts, strings, vertex, connect, solid, sheet, plate, disk, rod, tube, shaft, tilt, finish };
}
