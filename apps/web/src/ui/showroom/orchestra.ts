/** The violin family, the flute and the vibraphone, from the measures of real ones. */
import { curve, inset, MAT, meshBuilder, oval, ribbon, type GuitarMesh, type Point, type Section } from './mesh';

export const ORCHESTRA = ['violin', 'viola', 'cello', 'uprightBass', 'flute', 'vibraphone'] as const;
export type OrchestraModel = (typeof ORCHESTRA)[number];

/** Every length of a viol is a share of its body, which is this long in every model. */
const BODY = 4.2;

interface Viol {
  /** How deep the ribs are, and from the top of the body to the nut. */
  ribs: number;
  neck: number;
  /** A double bass has the shoulders of a viol, so that the player can reach over them. */
  sloped?: boolean;
  /** How much wider or narrower than a violin, for its length. */
  wide: number;
  /** Strings, pegs and pin grow more slowly than the body. */
  stout: number;
  chinRest?: boolean;
  machines?: boolean;
  /** The metal pin it stands on. */
  pin?: number;
  /** How many strings are tuned at the tailpiece. */
  fine: number;
}

const VIOLS: Record<'violin' | 'viola' | 'cello' | 'uprightBass', Viol> = {
  violin: { ribs: 0.086, neck: 0.365, wide: 1, stout: 1, chinRest: true, fine: 1 },
  viola: { ribs: 0.096, neck: 0.36, wide: 1.035, stout: 1.02, chinRest: true, fine: 1 },
  cello: { ribs: 0.158, neck: 0.37, wide: 1, stout: 0.92, pin: 0.3, fine: 4 },
  uprightBass: { ribs: 0.178, neck: 0.4, sloped: true, wide: 1.02, stout: 0.95, machines: true, pin: 0.16, fine: 0 },
};

/** The right half of the outline from the button up, in three pieces that meet at the corners. */
const LOWER: Point[] = [[0, 0], [0.08, 0.003], [0.17, 0.026], [0.243, 0.082], [0.284, 0.155], [0.2905, 0.215], [0.278, 0.29], [0.252, 0.352], [0.238, 0.39], [0.241, 0.411], [0.259, 0.424]];
const WAIST: Point[] = [[0.259, 0.424], [0.243, 0.435], [0.205, 0.452], [0.171, 0.49], [0.1555, 0.54], [0.162, 0.592], [0.184, 0.63], [0.206, 0.645], [0.219, 0.652]];
const UPPER: Point[] = [[0.219, 0.652], [0.2, 0.666], [0.196, 0.685], [0.208, 0.73], [0.229, 0.785], [0.2345, 0.83], [0.222, 0.888], [0.185, 0.945], [0.13, 0.98], [0.07, 0.996], [0, 1]];
const SHOULDERS: Point[] = [[0.219, 0.652], [0.199, 0.666], [0.194, 0.685], [0.205, 0.73], [0.219, 0.775], [0.214, 0.825], [0.182, 0.88], [0.128, 0.93], [0.079, 0.97], [0.052, 0.996], [0, 1]];

export function orchestraMesh(model: OrchestraModel): GuitarMesh {
  const mesh = meshBuilder();
  if (model === 'flute') flute(mesh);
  else if (model === 'vibraphone') vibraphone(mesh);
  else viol(mesh, VIOLS[model]);
  // Turn each about its middle, as the other models on the stage.
  const { positions } = mesh;
  const moved: [number, number, number] = [0, 0, 0];
  for (const axis of [0, 1, 2] as const) {
    let min = Infinity,
      max = -Infinity;
    for (let i = axis; i < positions.length; i += 3) {
      min = Math.min(min, positions[i]!);
      max = Math.max(max, positions[i]!);
    }
    moved[axis] = -(min + max) / 2;
    for (let i = axis; i < positions.length; i += 3) positions[i] = positions[i]! + moved[axis];
  }
  return { ...mesh.finish(), moved };
}

type Mesh = ReturnType<typeof meshBuilder>;
const ease = (t: number) => {
  const c = Math.max(0, Math.min(1, t));
  return c * c * (3 - 2 * c);
};

/** One cross-section of a long part that goes up the instrument. */
interface Slice {
  y: number;
  half: number;
  top: number;
  bottom: number;
  /** How much the middle stands over the edges, on top and below. */
  crown?: number;
  belly?: number;
}

/** A long part from its cross-sections: fingerboards, necks and tailpieces. */
function loft({ vertex, connect, indices }: Mesh, slices: Slice[], mat: number): void {
  const across = 12;
  const outline = ({ half, top, bottom, crown = 0, belly = 0 }: Slice): Point[] => [
    ...Array.from({ length: across + 1 }, (_, i): Point => {
      const v = 1 - (2 * i) / across;
      return [half * v, top + crown * (1 - v * v) - crown];
    }),
    ...Array.from({ length: across + 1 }, (_, i): Point => {
      const v = -1 + (2 * i) / across;
      return [half * v * (belly ? Math.sqrt(Math.max(0, 1 - (0.12 * i * (across - i)) / across ** 2)) : 1), bottom - belly * Math.sqrt(Math.max(0, 1 - v * v))];
    }),
  ];
  let previous: number[] = [];
  slices.forEach((slice, k) => {
    const ring = outline(slice);
    const loop = ring.map(([x, z], i) => {
      const [ax, az] = ring.at(i - 1)!,
        [bx, bz] = ring[(i + 1) % ring.length]!;
      return vertex(x, slice.y, z, [az - bz || 0.0001, 0, bx - ax || 0.0001].map((n) => -n) as [number, number, number], mat);
    });
    if (previous.length) connect(previous, loop);
    if (k === 0 || k === slices.length - 1) {
      const up = k ? 1 : -1;
      const cap = ring.map(([x, z]) => vertex(x, slice.y, z, [0, up, 0], mat));
      const middle = vertex(0, slice.y, (slice.top + slice.bottom) / 2, [0, up, 0], mat);
      cap.forEach((at, i) => indices.push(middle, at, cap[(i + 1) % cap.length]!));
    }
    previous = loop;
  });
}

function viol(mesh: Mesh, { ribs, neck, sloped, wide, stout, chinRest, machines, pin, fine }: Viol): void {
  const { vertex, connect, indices, sheet, plate, disk, tube, shaft, tilt, strings } = mesh;
  const at = (share: number) => (share - 0.5) * BODY;
  const right = [LOWER, WAIST, sloped ? SHOULDERS : UPPER].flatMap((part, i) => curve(part, 5).slice(i ? 1 : 0)).map(([x, y]): Point => [x * wide * BODY, at(y)]);
  const outline = [...right, ...right.slice(1, -1).reverse().map(([x, y]): Point => [-x, y])];

  // ---------------------------------------------------------------- the plates
  const halfAt = (y: number) => {
    const i = Math.max(1, right.findIndex((p) => p[1] >= y));
    const [ax, ay] = right[i - 1]!,
      [bx, by] = right[i] ?? right[i - 1]!;
    return by === ay ? bx : ax + ((bx - ax) * (y - ay)) / (by - ay);
  };
  // The arch follows the body without its corners.
  const softHalf = (y: number) => {
    let sum = 0;
    for (let k = -4; k <= 4; k++) sum += halfAt(Math.max(at(0.004), Math.min(at(0.996), y + k * 0.011 * BODY)));
    return sum / 9;
  };
  const arch = 0.044 * BODY;
  const height = (x: number, y: number) => {
    const across = Math.min(1, Math.abs(x) / (softHalf(y) * 0.955));
    const along = 1 - Math.abs((2 * y) / BODY);
    return arch * (0.5 + 0.5 * Math.cos(Math.PI * across)) ** 0.82 * ease(along / 0.36);
  };
  const leaning = (x: number, y: number): [number, number, number] => [height(x - 0.02, y) - height(x + 0.02, y), height(x, y - 0.02) - height(x, y + 0.02), 0.04];
  const deep = ribs * BODY,
    edge = 0.014 * BODY,
    over = 0.0085 * BODY;
  // From the back to the front: its rounded edge, the ribs a little inside, and the edge of the top.
  const turns: [by: number, z: number, angle: number, mat: number][] = [
    [0.02, -deep - 2 * edge, -1.4, MAT.back], [0.004, -deep - 1.75 * edge, -0.7, MAT.side], [0, -deep - 1.5 * edge, 0, MAT.side], [0.004, -deep - 1.25 * edge, 0.7, MAT.side],
    [over, -deep - edge, 1.5, MAT.side], [over, -deep - edge, 0, MAT.side], [over, -edge, 0, MAT.side], [over, -edge, -1.5, MAT.side],
    [0.004, -0.75 * edge, -0.7, MAT.lacquer], [0, -0.5 * edge, 0, MAT.lacquer], [0.004, -0.2 * edge, 0.8, MAT.lacquer], [0.02, 0, 1.4, MAT.lacquer],
  ];
  let previous: number[] = [];
  for (const [by, z, angle, mat] of turns) {
    const loop = inset(outline, by).map(([x, y], i) => {
      const a = outline.at(i - 1)!,
        b = outline[(i + 1) % outline.length]!;
      const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
      return vertex(x, y, z, [(Math.cos(angle) * (b[1] - a[1])) / length, (Math.cos(angle) * (a[0] - b[0])) / length, Math.sin(angle)], mat);
    });
    if (previous.length) connect(previous, loop);
    previous = loop;
  }
  const rim = inset(outline, 0.02).slice(0, right.length);
  for (const front of [true, false]) {
    let row: number[] = [];
    for (const [half, y] of rim) {
      const next = Array.from({ length: 41 }, (_, i) => {
        const x = half * (i / 20 - 1);
        const [nx, ny, nz] = leaning(x, y);
        return front ? vertex(x, y, height(x, y), [nx, ny, nz], MAT.lacquer) : vertex(x, y, -deep - 2 * edge - 0.85 * height(x, y), [nx * 0.85, ny * 0.85, -nz], MAT.back);
      });
      for (let i = 1; i < row.length; i++) indices.push(row[i - 1]!, row[i]!, next[i]!, row[i - 1]!, next[i]!, next[i - 1]!);
      row = next;
    }
  }

  // ---------------------------------------------------------------- what lies on the top
  const laid = (left: Point[], other: Point[], lift: number, mat: number) => {
    let last: [number, number] | undefined;
    left.forEach((p, i) => {
      const pair = [p, other[i]!].map(([x, y]) => vertex(x, y, height(x, y) + lift, leaning(x, y), mat)) as [number, number];
      if (last) indices.push(last[0], last[1], pair[1], last[0], pair[1], pair[0]);
      last = pair;
    });
  };
  // Three thin strips let into the edge, which look like one line from here.
  const outer = inset(outline, 0.017 * BODY),
    inner = inset(outline, 0.0205 * BODY);
  // At a corner the two sides would cross. What has come too near the edge is left out, and the rest meets in a point.
  const clear = (p: Point, by: number) => outline.every(([x, y]) => Math.hypot(x - p[0], y - p[1]) > 0.97 * by);
  const fair = outline.map((_, i) => i).filter((i) => clear(outer[i]!, 0.017 * BODY) && clear(inner[i]!, 0.0205 * BODY));
  fair.push(fair[0]!);
  laid(fair.map((i) => outer[i]!), fair.map((i) => inner[i]!), 0.004, MAT.dark);
  for (const side of [-1, 1]) {
    const line = curve([[0.06, 0.546], [0.0705, 0.566], [0.0905, 0.564], [0.101, 0.537], [0.1055, 0.5], [0.1125, 0.452], [0.1205, 0.41], [0.127, 0.371], [0.1385, 0.342], [0.157, 0.342], [0.1655, 0.361]], 8).map(([x, y]): Point => [side * x * wide * BODY, at(y)]);
    const last = line.length - 1;
    const cut = ribbon(line, line.map((_, i) => BODY * (0.0042 + 0.0145 * Math.sin((Math.PI * i) / last) ** 1.7)));
    laid(cut.slice(0, line.length), cut.slice(line.length).reverse(), 0.006, MAT.recess);
    for (const [[x, y], r] of [[line[0]!, 0.0095], [line[last]!, 0.0125]] as const) {
      const ring = Array.from({ length: 25 }, (_, i): Point => [x + r * BODY * Math.cos((i * Math.PI) / 12), y + r * BODY * Math.sin((i * Math.PI) / 12)]);
      laid(ring, ring.map(() => [x, y] as Point), 0.007, MAT.recess);
    }
    // The nicks say where the bridge stands.
    const nick = side * 0.1125 * wide * BODY;
    laid([[nick - 0.013 * BODY, at(0.4505)], [nick + 0.013 * BODY, at(0.4505)]], [[nick - 0.013 * BODY, at(0.4545)], [nick + 0.013 * BODY, at(0.4545)]], 0.0065, MAT.recess);
  }

  // ---------------------------------------------------------------- neck, fingerboard and head
  const nut = 1 + neck,
    stop = 0.452,
    boardEnd = 0.6;
  const slim = 0.0335 * stout;
  // The board rises towards the bridge, a little under the strings.
  const boardAt = (share: number) => BODY * (0.108 - ((share - boardEnd) / (nut - boardEnd)) * 0.064);
  const boardHalf = (share: number) => BODY * (0.059 * stout - ((share - boardEnd) / (nut - boardEnd)) * (0.059 * stout - slim));
  loft(mesh, [boardEnd, 0.7, 0.85, 1, 1.15, nut].map((share) => ({ y: at(share), half: boardHalf(share), top: boardAt(share), bottom: boardAt(share) - 0.024 * BODY, crown: 0.19 * boardHalf(share) })), MAT.board);
  loft(mesh, [
    { y: at(0.965), half: 0.042 * BODY, top: boardAt(0.965) - 0.024 * BODY, bottom: -0.4 * deep, belly: 0.6 * deep },
    { y: at(1.02), half: 0.036 * BODY, top: boardAt(1.02) - 0.024 * BODY, bottom: -0.25 * deep, belly: 0.3 * deep },
    { y: at(1.06), half: 0.0335 * BODY, top: boardAt(1.06) - 0.024 * BODY, bottom: boardAt(1.06) - 0.036 * BODY, belly: 0.034 * BODY },
    { y: at(1.2), half: 0.0325 * BODY, top: boardAt(1.2) - 0.024 * BODY, bottom: boardAt(1.2) - 0.034 * BODY, belly: 0.028 * BODY },
    { y: at(nut), half: slim * BODY, top: boardAt(nut) - 0.022 * BODY, bottom: boardAt(nut) - 0.034 * BODY, belly: 0.026 * BODY },
  ], MAT.neck);
  plate(0, at(nut + 0.006), 2 * slim * BODY, 0.014 * BODY, boardAt(nut) + 0.006 * BODY, MAT.dark, 0.03 * BODY);
  // The peg box leans back, with a slot between its cheeks.
  const boxEnd = nut + 0.2;
  const leanAt = (share: number) => boardAt(nut) - 0.012 * BODY - ((share - nut) / 0.2) ** 1.5 * 0.052 * BODY;
  const boxHalf = (share: number) => BODY * (slim - ((share - nut) / 0.2) * 0.0115);
  const steps = [nut + 0.012, nut + 0.06, nut + 0.11, nut + 0.16, boxEnd];
  loft(mesh, steps.map((share) => ({ y: at(share), half: boxHalf(share), top: leanAt(share), bottom: leanAt(share) - 0.05 * BODY, belly: 0.012 * BODY })), MAT.neck);
  loft(mesh, steps.slice(0, -1).concat(boxEnd - 0.016).map((share, i) => ({ y: at(share + (i ? 0 : 0.006)), half: boxHalf(share) * 0.56, top: leanAt(share) + 0.0022 * BODY, bottom: leanAt(share) - 0.01 * BODY })), MAT.recess);
  // The scroll winds inwards and outwards at once, on both sides of a core.
  const eye: [number, number] = [at(boxEnd + 0.037), leanAt(boxEnd) - 0.021 * BODY];
  const wound = 2.35 * 2 * Math.PI,
    from = -1.95;
  for (const side of [-1, 1]) {
    const path = Array.from({ length: 90 }, (_, i): Section => {
      const t = i / 89,
        angle = from + t * wound,
        r = BODY * 0.046 * Math.exp(-1.75 * t);
      return [side * BODY * (0.0125 + 0.034 * t ** 1.15), eye[0] + r * Math.cos(angle), eye[1] + r * Math.sin(angle), BODY * (0.0165 - 0.0085 * t)];
    });
    tube(path, MAT.neck, 14);
    shaft([0, ...eye], [side * 0.05 * BODY, ...eye], 0.031 * BODY, MAT.neck, 0.0115 * BODY);
    shaft([side * 0.045 * BODY, ...eye], [side * 0.0535 * BODY, ...eye], 0.0105 * BODY, MAT.neck, 0.0075 * BODY);
  }

  // ---------------------------------------------------------------- pegs and strings
  const top = (v: number) => BODY * (0.1375 - 0.0135 * v * v);
  [0, 1, 2, 3].forEach((i) => {
    // As counted across from the lowest. The outer two go to the pegs next to the nut.
    const v = (i - 1.5) / 1.5,
      side = i < 2 ? -1 : 1,
      far = i === 1 || i === 2;
    const share = nut + (far ? 0.14 : 0.05) + (side > 0 ? 0.036 : 0);
    const y = at(share),
      z = leanAt(share) - 0.02 * BODY,
      cheek = boxHalf(share);
    if (machines) {
      const brass = MAT.brass;
      shaft([-side * cheek, y, z], [side * (cheek + 0.05 * BODY), y, z], 0.007 * BODY, brass);
      disk(side * (cheek + 0.012 * BODY), y, 0.019 * BODY, z + 0.012 * BODY, brass, 0.024 * BODY);
      sheet(oval(side * (cheek + 0.068 * BODY), y, 0.024 * BODY, 0.019 * BODY), z - 0.005 * BODY, z + 0.007 * BODY, brass, 0.004 * BODY, 0.7);
    } else {
      shaft([-side * (cheek + 0.006 * BODY), y, z], [side * (cheek + 0.034 * BODY), y, z], 0.0068 * BODY, MAT.dark, 0.0098 * BODY);
      disk(side * (cheek + 0.033 * BODY), y, 0.0125 * BODY, z + 0.011 * BODY, MAT.dark, 0.022 * BODY, 1.1);
      sheet(oval(side * (cheek + 0.064 * BODY), y, 0.029 * BODY, 0.0225 * BODY), z - 0.008 * BODY, z + 0.009 * BODY, MAT.dark, 0.006 * BODY, 0.8);
      disk(side * (cheek + 0.0945 * BODY), y, 0.0045 * BODY, z + 0.006 * BODY, MAT.pearl, 0.009 * BODY);
    }
    const thick = [0.0118, 0.0104, 0.0086, 0.0066][i]! * (pin ? 1.25 : 1);
    const path: Section[] = [
      [v * 0.0415 * BODY, at(0.292), BODY * 0.092, thick],
      [v * 0.049 * stout * BODY, at(stop), top(v), thick],
      [v * 0.0238 * stout * BODY, at(nut + 0.004), boardAt(nut) + 0.008 * BODY - 0.19 * slim * BODY * v * v * 0.5, thick],
      [-side * cheek * 0.2, y, z + 0.012 * BODY, thick],
    ];
    tube(path, MAT.wire, 8);
    strings.push({ from: [path[1]![0], path[1]![1]], to: [path[2]![0], path[2]![1]], radius: thick });
  });

  // ---------------------------------------------------------------- bridge, tailpiece and what holds it
  const foot = height(0, at(stop)) / BODY;
  const halfBridge: Point[] = [[0, 0.02], [0.014, 0.017], [0.025, 0.004], [0.032, 0], [0.0565, -0.004], [0.0585, 0.003], [0.047, 0.012], [0.041, 0.024], [0.043, 0.036], [0.053, 0.047], [0.051, 0.057], [0.0535, 0.0815], [0.034, 0.0905], [0.016, 0.0945], [0, 0.0955]];
  tilt(Math.PI / 2, at(stop), foot * BODY, () => {
    const shape = [...halfBridge, ...halfBridge.slice(1, -1).reverse().map(([x, z]): Point => [-x, z])].map(([x, z]): Point => [x * BODY * (stout > 1 ? 1 : 0.5 + stout / 2), z * BODY]);
    sheet(shape, -0.0075 * BODY, 0.0055 * BODY, MAT.binding, 0.0025 * BODY);
    for (const [x, z, r] of [[0, 0.05, 0.0085], [-0.027, 0.034, 0.0065], [0.027, 0.034, 0.0065]] as const) disk(x * BODY, z * BODY, r * BODY, 0.0058 * BODY, MAT.recess, 0.0142 * BODY);
  });
  loft(mesh, [[0.026, 0.026, 0.05], [0.08, 0.0315, 0.064], [0.16, 0.041, 0.081], [0.24, 0.051, 0.0945], [0.285, 0.0555, 0.098], [0.297, 0.05, 0.096]].map(([share, half, z]) => ({ y: at(share!), half: half! * BODY, top: z! * BODY, bottom: (z! - 0.014) * BODY, crown: 0.0125 * BODY })), MAT.board);
  plate(0, at(0.272), 0.098 * BODY, 0.005 * BODY, 0.0985 * BODY, MAT.pearl, 0.006 * BODY);
  for (let i = 4 - fine; i < 4; i++) {
    const x = ((i - 1.5) / 1.5) * 0.038 * BODY;
    shaft([x, at(0.243), 0.095 * BODY], [x, at(0.243), 0.118 * BODY], 0.0085 * BODY, MAT.metal);
    plate(x, at(0.262), 0.011 * BODY, 0.05 * BODY, 0.1 * BODY, MAT.metal, 0.012 * BODY);
  }
  for (const side of [-1, 1]) shaft([side * 0.012 * BODY, at(0.03), 0.045 * BODY], [side * 0.008 * BODY, at(-0.002), 0.004 * BODY], 0.0042 * BODY, MAT.dark);
  plate(0, at(0.004), 0.085 * BODY, 0.014 * BODY, 0.011 * BODY, MAT.dark, 0.02 * BODY);
  if (chinRest) {
    // A shallow cup over the lower left, held by two screws at the edge.
    const cup = curve([[-0.02, 0.028], [-0.06, 0.006], [-0.13, 0.012], [-0.195, 0.045], [-0.222, 0.1], [-0.2, 0.15], [-0.15, 0.17], [-0.105, 0.155], [-0.07, 0.115], [-0.04, 0.072], [-0.02, 0.028]], 7).slice(0, -1).map(([x, y]): Point => [x * BODY, at(y)]);
    sheet(cup, 0.036 * BODY, 0.068 * BODY, MAT.dark, 0.02 * BODY, 0.24);
    for (const x of [-0.075, -0.115]) shaft([x * BODY, at(0.022), 0.04 * BODY], [x * BODY, at(0.012), -deep - edge], 0.0055 * BODY, MAT.metal);
  }
  const middle = -deep / 2 - edge;
  shaft([0, at(-0.018), middle], [0, at(0.004), middle], 0.02 * BODY, MAT.dark, 0.016 * BODY);
  if (pin) {
    shaft([0, at(-0.045), middle], [0, at(-0.016), middle], 0.013 * BODY, MAT.dark, 0.019 * BODY);
    shaft([0, at(-pin), middle], [0, at(-0.04), middle], 0.0075 * BODY, MAT.metal);
    shaft([0, at(-pin - 0.022), middle], [0, at(-pin), middle], 0.0135 * BODY, MAT.dark, 0.011 * BODY);
  }
}

/** A concert flute in C, 67 cm long and 19 mm wide, in decimetres. The keys look at the player. */
function flute({ tube, shaft, sheet, disk, rod, plate }: Mesh): void {
  const r = 0.096;
  const ring = (x: number, long: number, wide: number) => tube([[x - long / 2, 0, 0, wide * 0.94], [x - long / 2 + 0.02, 0, 0, wide], [x + long / 2 - 0.02, 0, 0, wide], [x + long / 2, 0, 0, wide * 0.94]], MAT.metal, 40);
  // The head joint narrows towards its crown.
  tube([[-3.34, 0, 0, 0.082], [-2.4, 0, 0, 0.09], [-1.2, 0, 0, r], [1.98, 0, 0, r], [3.32, 0, 0, r]], MAT.metal, 48);
  tube([[-3.42, 0, 0, 0.06], [-3.4, 0, 0, 0.086], [-3.33, 0, 0, 0.09], [-3.31, 0, 0, 0.084]], MAT.metal, 40);
  ring(-1.16, 0.34, 0.112);
  for (const x of [-1.31, -1.01, 1.94, 2.06]) ring(x, 0.045, 0.12);
  ring(2, 0.13, 0.109);
  ring(3.31, 0.05, 0.109);
  sheet(oval(-2.62, -0.012, 0.29, 0.148), 0.05, 0.122, MAT.metal, 0.05, 0.5);
  sheet(oval(-2.62, 0, 0.062, 0.05), 0.11, 0.139, MAT.recess, 0.004);
  // Keys sit on rods that run beside the tube, on small posts.
  const key = (x: number, size: number, off = 0, open = false, side = -1) => {
    rod([x, side * 0.15], [x, off], 0.05, 0.142);
    disk(x, off, size * 1.02, 0.15, MAT.metal, 0.05);
    sheet(oval(x, off, size, size), 0.14, 0.186, MAT.metal, 0.018, open ? 0.12 : 0.55);
    if (open) {
      disk(x, off, size * 0.5, 0.19, MAT.metal, 0.01);
      disk(x, off, size * 0.36, 0.1935, MAT.recess, 0.006);
    }
  };
  for (const [a, b] of [[-0.78, 0.62], [0.68, 1.86], [2.14, 3.08]] as const) {
    shaft([a, -0.15, 0.105], [b, -0.15, 0.105], 0.021, MAT.metal);
    for (let i = 0; i < 4; i++) {
      const x = a + ((b - a) * i) / 3;
      shaft([x, -0.15, 0.02], [x, -0.15, 0.14], 0.02, MAT.metal);
      disk(x, -0.15, 0.03, 0.143, MAT.metal, 0.04);
    }
  }
  shaft([-0.55, 0.148, 0.09], [1.3, 0.148, 0.09], 0.016, MAT.metal);
  for (const x of [-0.55, 0.35, 1.3]) disk(x, 0.148, 0.026, 0.12, MAT.metal, 0.06);
  key(-0.66, 0.062, 0.03);
  key(-0.42, 0.085);
  key(-0.18, 0.085);
  [0.06, 0.3, 0.54].forEach((x, i) => key(x, 0.09, 0, i > 0));
  key(0.8, 0.09, -0.045);
  [1.04, 1.28, 1.52].forEach((x) => key(x, 0.092, 0, true));
  key(1.75, 0.096);
  for (const x of [0.18, 0.42]) key(x, 0.044, 0.1, false, 1);
  key(-0.3, 0.05, 0.105, false, 1);
  [2.3, 2.6, 2.89].forEach((x) => key(x, 0.1));
  // The little finger rests on these.
  plate(1.72, -0.225, 0.2, 0.075, 0.165, MAT.metal, 0.03);
  for (const [i, x] of [2.2, 2.38, 2.56].entries()) {
    plate(x, -0.24, 0.155, 0.1, 0.17 - 0.006 * i, MAT.metal, 0.03);
    shaft([x - 0.06, -0.178, 0.16], [x + 0.06, -0.178, 0.16], 0.018, MAT.metal);
  }
}

/** A vibraphone of three octaves, F to F, 1.4 m wide: the bars, a pipe under each, and the pedal that lets them ring. */
function vibraphone({ tilt, plate, disk, shaft, tube }: Mesh): void {
  const naturals = 22,
    step = 0.272;
  const place = (i: number) => (i - (naturals - 1) / 2) * step;
  const share = (x: number) => x / (naturals * step) + 0.5;
  const long = (x: number) => 2.02 - 0.96 * share(x);
  /** Low pipes are long. So that it looks well, those of the player's side come down again at the high end. */
  const pipe = (x: number, front: boolean) => (front ? 2.15 - 1.72 * Math.sin(Math.PI * share(x)) ** 0.8 * 0.72 - 0.35 * share(x) : 2.05 - 1.55 * share(x));
  const row = (x: number, front: boolean) => {
    const v = front ? -0.16 - long(x) / 2 : 0.18 + long(x) / 2;
    tilt(-Math.PI / 2, 0, 0, () => {
      plate(x, v, 0.246, long(x), 0.1 + (front ? 0 : 0.1), MAT.metal, 0.062);
      // A cord goes through every bar at its two still points.
      for (const s of [-1, 1]) disk(x, v + s * 0.28 * long(x), 0.024, 0.102 + (front ? 0 : 0.1), MAT.recess, 0.004);
    });
    const z = -v;
    shaft([x, -0.09, z], [x, -pipe(x, front), z], 0.108, MAT.brass);
    tube([[x, -pipe(x, front) - 0.012, z, 0.114], [x, -pipe(x, front) + 0.03, z, 0.114]], MAT.brass, 20);
  };
  for (let i = 0; i < naturals; i++) {
    row(place(i), true);
    if (i + 1 < naturals && [0, 1, 2, 4, 5].includes(i % 7)) row(place(i) + step / 2, false);
  }
  const end = (naturals * step) / 2 + 0.16;
  // Rails run in the direction of the bars' still points, closer together at the high end.
  for (const front of [true, false])
    for (const s of [-1, 1]) {
      const at = (x: number) => (front ? 1 : -1) * ((front ? 0.16 : 0.18) + long(x) * (0.5 + s * 0.28));
      shaft([-end, 0, at(-end)], [end, 0, at(end)], 0.034, MAT.dark);
    }
  for (const side of [-1, 1]) {
    const x = side * end,
      reach = long(x) + 0.34;
    plateAcross(tilt, plate, x, reach);
    for (const s of [-1, 1]) {
      shaft([x, -0.1, s * reach * 0.72], [x + side * 0.05, -3.02, s * 1.42], 0.062, MAT.metal);
      shaft([x + side * 0.05, -3.14, s * 1.42 - 0.05], [x + side * 0.05, -3.14, s * 1.42 + 0.05], 0.135, MAT.dark);
    }
    shaft([x + side * 0.04, -2.55, -1.37], [x + side * 0.04, -2.55, 1.37], 0.05, MAT.metal);
  }
  shaft([-end - 0.03, -2.55, 0], [end + 0.03, -2.55, 0], 0.055, MAT.metal);
  // The pedal lifts a felt bar off the bars.
  shaft([0, -2.86, 0.6], [0, -0.1, 0.08], 0.024, MAT.metal);
  tilt(-Math.PI / 2 + 0.12, -2.9, 0.95, () => plate(0, 0, 2.3, 0.4, 0.05, MAT.metal, 0.05));
  for (const s of [-1, 1]) shaft([s * 0.98, -2.55, 0], [s * 0.98, -2.86, 0.76], 0.04, MAT.metal);
}

/** The board at either end that holds the rails. */
const plateAcross = (tilt: Mesh['tilt'], plate: Mesh['plate'], x: number, reach: number) => tilt(-Math.PI / 2, 0.02, 0, () => plate(x, 0, 0.16, 2 * reach, 0.06, MAT.dark, 0.2));
