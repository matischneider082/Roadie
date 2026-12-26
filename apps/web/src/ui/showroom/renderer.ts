import { buildShowcaseModel, MAT, type GuitarMesh, type Point, type ShowcaseModel } from './geometry';
import type { Finish, RGB } from './guitars';
import { fragmentShader, vertexShader } from './shaders';

// Keep labels and camera identifiers together for the control and the renderer.
export const CAMERAS = [
  { value: 'full', label: 'Full body' },
  { value: 'pickups', label: 'Pickups' },
  { value: 'headstock', label: 'Headstock' },
] as const;
export type Camera = (typeof CAMERAS)[number]['value'];
interface Pose {
  y: number;
  span: number;
  roll: number;
  yaw: number;
  pitch: number;
}
interface Frame {
  mesh: GuitarMesh;
  finish: Finish;
  elapsed: number;
  width: number;
  height: number;
  rotation: Float32Array;
  focus: number;
  unit: number;
  platter: [number, number, number, number];
}

// Keep zoom useful even on very small screens and clamp the vertical orbit short of inversion.
const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(max, value));

// Fit the long bass neck and allow a steeper display angle on narrow stages.
export function cameraPose(preset: Camera, nut: number, aspect: number): Pose {
  if (preset === 'headstock')
    return { y: nut + 0.84, span: Math.max(2.78, 2.1 / aspect), roll: 0.29, yaw: 0.24, pitch: -0.14 };
  if (preset === 'pickups')
    return { y: -0.085, span: Math.max(3.05, 2.94 / aspect), roll: 0.33, yaw: -0.23, pitch: 0.21 };
  // Leave space below the tail for the brushed platform.
  const roll = clamp(Math.atan(aspect) - 0.26, 0.16, 1.03),
    length = nut + 4.02;
  const span = Math.max(
    (length * Math.cos(roll) + 1.46 * Math.sin(roll)) / 0.91,
    (length * Math.sin(roll) + 1.75 * Math.cos(roll)) / (aspect * 0.92),
  );
  return { y: (nut - 0.3) / 2 - 0.26, span, roll, yaw: -0.31, pitch: 0.072 };
}

// Compose yaw, elevation and presentation tilt once per frame, in column-major order.
function orientation(yaw: number, pitch: number, roll: number): Float32Array {
  // Shared trigonometric terms keep software and WebGL projection exactly alike.
  const c = Math.cos(yaw),
    s = Math.sin(yaw),
    a = Math.cos(pitch),
    b = Math.sin(pitch);
  const u = Math.cos(roll),
    v = Math.sin(roll);
  return new Float32Array([
    u * c + v * b * s,
    -v * c + u * b * s,
    -a * s,
    v * a,
    u * a,
    b,
    u * s - v * b * c,
    -v * s - u * b * c,
    a * c,
  ]);
}

// Perspective projection for both the turntable contact point and the vector fallback.
function project(frame: Frame, x: number, y: number, z: number): Point {
  // Match the vertex shader's long studio lens.
  const m = frame.rotation,
    dy = y - frame.focus;
  const scale = frame.unit / (1 - (x * m[2]! + dy * m[5]! + z * m[8]!) / 24);
  return [
    frame.width / 2 + scale * (x * m[0]! + dy * m[3]! + z * m[6]!),
    frame.height / 2 - scale * (x * m[1]! + dy * m[4]! + z * m[7]!),
  ];
}

// Convert the shared sRGB triples into CSS without rounding at material definition time.
export function cssColor(rgb: RGB, light = 1): string {
  return 'rgb(' + rgb.map((c) => Math.round(255 * c * light)).join(' ') + ')';
}

// Paint the same contoured profiles at device resolution when no WebGL context is available.
function paint(ctx: CanvasRenderingContext2D, f: Frame): void {
  // The ellipse shares its anchor and dimensions with the shader's reflection pool.
  const { mesh, finish, unit, width, height, rotation } = f;
  const [cx, cy, rx, ry] = f.platter;
  ctx.clearRect(0, 0, width, height);
  ctx.save();
  ctx.translate(cx, height - cy);
  ctx.scale(rx, ry);
  // Tint the centre of the pool with the selected lacquer.
  const pool = ctx.createRadialGradient(0, 0, 0.01, 0, 0, 1);
  pool.addColorStop(0, 'rgb(12 12 11)');
  pool.addColorStop(0.38, cssColor(finish.body, 0.31));
  pool.addColorStop(1, 'rgb(48 49 45)');
  for (const r of [1, 0.94, 0.92, 0.78]) {
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, 2 * Math.PI);
    if (r === 1) {
      ctx.fillStyle = pool;
      ctx.fill();
    }
    ctx.strokeStyle = r === 0.94 ? 'rgb(224 172 97)' : 'rgb(82 81 72)';
    ctx.lineWidth = 0.009;
    ctx.stroke();
  }
  ctx.restore();

  // Sort front to back by local depth, reversing the stack when the player looks behind the neck.
  const front = rotation[8]! >= 0;
  const parts = [...mesh.parts].sort((a, b) => (front ? a.top - b.top : b.bottom - a.bottom));
  const colors: RGB[] = [
    finish.body,
    finish.edge,
    [0.94, 0.87, 0.71],
    finish.neck,
    finish.fretboard,
    finish.pickguard,
    finish.hardware,
    [0.084, 0.08, 0.074],
    [0.92, 0.89, 0.8],
    [0.055, 0.042, 0.035],
    [0.86, 0.61, 0.28],
    finish.hardware,
    [0.56, 0.33, 0.12],
    finish.edge,
  ];

  // A single depth cannot describe the curved pipes, angled lids or crossed stands.
  if (!mesh.nut) return paintTriangles(ctx, f, colors);

  // Build closed projected paths so edges, lacquer and grain share one exact clipping mask.
  function path(outline: Point[], z: number): Path2D {
    // Canvas accepts a line as the first subpath point.
    const shape = new Path2D();
    for (const [x, y] of outline) shape.lineTo(...project(f, x, y, z));
    shape.closePath();
    return shape;
  }

  for (const part of parts) {
    // Paint the thickness of the body, neck and hardware before covering the near face.
    const { outline, material: mat, bottom, top } = part;
    const z = front ? top : bottom,
      base = colors[mat]!;
    const face = path(outline, z);
    if (top - bottom > 0.046) {
      ctx.fillStyle = cssColor(mat === MAT.lacquer ? finish.edge : base, 0.55);
      ctx.fill(path(outline, front ? bottom : top));
      ctx.beginPath();
      for (const [i, [x, y]] of outline.entries()) {
        // Bridge both rims with an opaque wall at steep viewing angles.
        const a = outline.at(i - 1)!;
        ctx.moveTo(...project(f, x, y, top));
        ctx.lineTo(...project(f, ...a, top));
        ctx.lineTo(...project(f, ...a, bottom));
        ctx.lineTo(...project(f, x, y, bottom));
        ctx.closePath();
      }
      ctx.fill();
    }
    if (mat === MAT.lacquer) {
      // Broad amber burst and fine grain remain legible without per-triangle rasterisation.
      const [x, y] = project(f, 0, -0.32, z),
        burst = ctx.createRadialGradient(x, y, 0.1 * unit, x, y, 1.83 * unit);
      burst.addColorStop(0, cssColor(finish.body, front ? 1.17 : 0.72));
      burst.addColorStop(0.53, cssColor(finish.body, front ? 0.97 : 0.54));
      burst.addColorStop(1, cssColor(finish.edge, 0.74));
      ctx.fillStyle = burst;
      ctx.fill(face);
      ctx.save();
      ctx.clip(face);
      ctx.lineWidth = Math.max(0.7, unit * 0.009);
      if (finish.grain !== 'solid' && finish.grain !== 'metallic') {
        ctx.beginPath();
        for (let j = -103; j <= 103; j++) {
          for (let k = -10; k <= 10; k++) {
            // Bookmatch wavy fibres about the centre, using straight lines on spruce.
            const curl = finish.grain === 'flame',
              a = k * 0.26,
              b = j * 0.024 + 0.021 * Math.sin(j * 0.39 + Math.abs(a) * 6);
            const p = project(f, curl ? a : b, curl ? b : a, z);
            if (k === -10) ctx.moveTo(...p);
            else ctx.lineTo(...p);
          }
        }
        ctx.strokeStyle = 'rgb(50 23 9 / 0.14)';
        ctx.stroke();
      }
      // Sweep the key light across the carved top without washing out the burst.
      const light = ctx.createLinearGradient(x - unit, y, x + unit, y + unit * 0.3);
      light.addColorStop(0, 'rgb(255 237 199 / 0.28)');
      light.addColorStop(0.42, 'transparent');
      light.addColorStop(1, 'rgb(22 14 10 / 0.3)');
      ctx.fillStyle = light;
      ctx.fill(face);
      ctx.restore();
      ctx.strokeStyle = cssColor(finish.pickguard, 0.93);
      ctx.lineWidth = unit * 0.023;
      ctx.stroke(face);
    } else {
      // Metal alternates reflected dark and bright bands across its face.
      const start = project(f, ...outline[0]!, z),
        end = project(f, ...outline[Math.floor(outline.length / 2)]!, z);
      const ramp = ctx.createLinearGradient(...start, ...end);
      ramp.addColorStop(0, cssColor(base, 0.63));
      ramp.addColorStop(0.34, cssColor(base, mat === MAT.metal ? 1.34 : 1.08));
      ramp.addColorStop(0.77, cssColor(base, mat === MAT.metal ? 0.66 : 0.94));
      ramp.addColorStop(1, cssColor(base, 1.12));
      ctx.fillStyle = ramp;
      ctx.fill(face);
      ctx.strokeStyle = cssColor(base, 0.52);
      ctx.lineWidth = 0.65;
      ctx.stroke(face);
    }
  }
  if (!front) return;
  for (const [i, { from, to, radius }] of mesh.strings.entries()) {
    // Pin the standing wave at the nut and saddle.
    const t = Math.max(0, f.elapsed - i * 0.036),
      phase = t * (42 + i * 7);
    ctx.beginPath();
    for (let j = 0; j <= 72; j++) {
      // A shorter second mode gives each pluck a changing outline.
      const s = j / 72,
        wave = Math.sin(Math.PI * s) * (Math.sin(phase) + 0.38 * Math.cos(Math.PI * s) * Math.sin(phase * 2));
      const x = from[0] + (to[0] - from[0]) * s + 0.054 * Math.exp(-2.35 * t) * wave;
      ctx.lineTo(...project(f, x, from[1] + (to[1] - from[1]) * s, 0.469));
    }
    ctx.lineWidth = Math.max(1, 2 * radius * unit);
    ctx.strokeStyle = 'rgb(248 234 200)';
    ctx.stroke();
  }
}

// Compile and own the complete GL resource set, including partial allocations on a failed link.
function webgl(gl: WebGL2RenderingContext) {
  // The VAO tracks both the attribute bindings and the triangle element buffer.
  const program = gl.createProgram(),
    vao = gl.createVertexArray();
  const buffers = Array.from({ length: 5 }, () => gl.createBuffer());
  const shaders: WebGLShader[] = [];
  // A teardown is also safe during context loss, when all handles are already invalid.
  function dispose(): void {
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    gl.useProgram(null);
    for (const shader of shaders) gl.deleteShader(shader);
    for (const buffer of buffers) if (buffer) gl.deleteBuffer(buffer);
    if (vao) gl.deleteVertexArray(vao);
    if (program) gl.deleteProgram(program);
  }
  if (!program || !vao || buffers.some((buffer) => !buffer)) {
    dispose();
    throw new Error('WebGL resource allocation failed');
  }
  try {
    for (const [type, source] of [
      [gl.VERTEX_SHADER, vertexShader],
      [gl.FRAGMENT_SHADER, fragmentShader],
    ] as const) {
      // Keep diagnostics available on driver-specific compilation failures.
      const shader = gl.createShader(type)!;
      shaders.push(shader);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS))
        throw new Error(gl.getShaderInfoLog(shader) ?? 'Shader error');
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(program) ?? 'Link error');
  } catch (error) {
    dispose();
    throw error;
  }
  // Cache locations and upload the mesh only on selection, never on a finish change.
  const uniform = (name: string) => gl.getUniformLocation(program, name);
  const u = {
    rotation: uniform('rotation'),
    focus: uniform('focus'),
    scale: uniform('scale'),
    pixel: uniform('pixel'),
    elapsed: uniform('elapsed'),
    stage: uniform('stage'),
    platter: uniform('platter'),
    body: uniform('body'),
    edge: uniform('edge'),
    neck: uniform('neck'),
    board: uniform('board'),
    guard: uniform('guard'),
    hardware: uniform('hardware'),
    finish: uniform('finish'),
    grain: uniform('grain'),
    moved: uniform('moved'),
    usual: uniform('usual'),
  };
  // Remember which mesh the active vertex array refers to.
  let uploaded: GuitarMesh | undefined;

  // Draw the reflective stage first, then depth-test the complete instrument in one call.
  function draw(f: Frame): void {
    // A new context needs all bindings re-established.
    const { mesh, finish, width, height, unit } = f;
    gl.useProgram(program);
    gl.bindVertexArray(vao);
    if (uploaded !== mesh) {
      [mesh.positions, mesh.normals, mesh.uvs, mesh.materials].forEach((data, i) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, buffers[i]!);
        gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
        gl.enableVertexAttribArray(i);
        gl.vertexAttribPointer(i, [3, 3, 2, 1][i]!, i === 3 ? gl.UNSIGNED_BYTE : gl.FLOAT, false, 0, 0);
      });
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buffers[4]!);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.indices, gl.STATIC_DRAW);
      uploaded = mesh;
    }
    gl.viewport(0, 0, width, height);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix3fv(u.rotation, false, f.rotation);
    gl.uniform3f(u.focus, 0, f.focus, 0);
    gl.uniform2f(u.scale, (2 * unit) / width, (2 * unit) / height);
    gl.uniform1f(u.pixel, 1 / unit);
    gl.uniform1f(u.elapsed, f.elapsed);
    gl.uniform3f(u.body, ...finish.body);
    gl.uniform3f(u.edge, ...finish.edge);
    gl.uniform3f(u.neck, ...finish.neck);
    gl.uniform3f(u.board, ...finish.fretboard);
    gl.uniform3f(u.guard, ...finish.pickguard);
    gl.uniform3f(u.hardware, ...finish.hardware);
    gl.uniform3f(u.finish, finish.metalness, finish.roughness, finish.clearcoat);
    gl.uniform1i(u.grain, ['flame', 'spruce', 'mahogany', 'ash', 'metallic', 'solid'].indexOf(finish.grain));
    gl.uniform3f(u.moved, ...mesh.moved);
    gl.uniform1f(u.usual, mesh.nut ? 1 : 0);
    gl.uniform4f(u.platter, ...f.platter);
    // A still stands on nothing.
    if (f.platter[2] > 0) {
      gl.uniform1i(u.stage, 1);
      gl.disable(gl.DEPTH_TEST);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
    gl.uniform1i(u.stage, 0);
    gl.enable(gl.DEPTH_TEST);
    gl.drawElements(gl.TRIANGLES, mesh.indices.length, gl.UNSIGNED_INT, 0);
  }
  return { draw, dispose };
}

/** How a still is taken: the neck to the right, low E on top, turned a little so that the edges catch the light. */
export interface Still {
  width: number;
  height: number;
  /** Pixels to one unit of the plan, the same for all of them, so that a bass is longer. */
  unit: number;
  /** The point of the plan that is in the middle. */
  focus: number;
  yaw?: number;
  pitch?: number;
  /** A quarter turn if not said, which puts the neck of a guitar to the right. */
  roll?: number;
}

/** Draws one model into a canvas of its own, for the pictures of site/tools/gear.mjs. Nothing is behind it. */
export function drawStill(id: ShowcaseModel, finish: Finish, { width, height, unit, focus, yaw = 0, pitch = 0, roll = Math.PI / 2 }: Still): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const gl = canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: false, preserveDrawingBuffer: true });
  if (!gl) throw new Error('A still needs WebGL 2');
  webgl(gl).draw({
    mesh: buildShowcaseModel(id),
    finish,
    elapsed: 8,
    width,
    height,
    rotation: orientation(yaw, pitch, roll),
    focus,
    unit,
    platter: [0, 0, 0, 0],
  });
  return canvas;
}

/** The same for whatever is no guitar, as it stands in the Showroom and as large as the canvas takes. */
export function drawPortrait(id: ShowcaseModel, finish: Finish, width: number, height: number): HTMLCanvasElement {
  const { span, yaw, pitch, roll } = stagePose(id, 'full');
  const frame: Frame = {
    mesh: buildShowcaseModel(id),
    finish,
    elapsed: 8,
    width,
    height,
    rotation: orientation(yaw, pitch, roll),
    focus: 0,
    unit: height / span,
    platter: [0, 0, 0, 0],
  };
  fitStage(frame);
  return drawStill(id, finish, { width, height, unit: frame.unit, focus: frame.focus, yaw, pitch, roll });
}

// Animate independently of React so drags and string motion never trigger a studio re-render.
export function createRenderer(host: HTMLElement, id: ShowcaseModel, finish: Finish, reduced: boolean) {
  // A second canvas is necessary after WebGL allocation because a canvas cannot change context type.
  const canvas = document.createElement('canvas'),
    fallback = document.createElement('canvas');
  host.append(canvas, fallback);
  // Retain a software context so recovery needs no canvas replacement.
  const ctx = fallback.getContext('2d');
  let gpu: ReturnType<typeof webgl> | undefined;
  // Camera targets are independent of the interpolated pose so a second transition starts in place.
  let mesh = buildShowcaseModel(id),
    preset: Camera = 'full',
    zoom = 1,
    yaw = 0,
    pitch = 0,
    velocity = 0;
  let from: Pose | undefined,
    current: Pose | undefined,
    started = 0,
    strum = -Infinity;
  let request = 0,
    previous = 0,
    dirty = true,
    auto = true,
    sway = 0;
  const pointers = new Map<number, PointerEvent>();
  const events = new AbortController();
  const options = { signal: events.signal };

  // Schedule only on demand when the system asks for reduced motion.
  function wake(): void {
    dirty = true;
    if (!request) request = requestAnimationFrame(draw);
  }

  // Show the vector layer until a lost or rejected context is usable again.
  function restore(): void {
    try {
      // Prefer multisampling for the fine frets and wound strings.
      const gl = canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: false });
      gpu = gl ? webgl(gl) : undefined;
    } catch (error) {
      console.warn('Using the Canvas showroom renderer.', error);
    }
    canvas.hidden = !gpu;
    fallback.hidden = !!gpu;
    wake();
  }
  // Permit restoration and keep the view interactive while the device recovers.
  canvas.addEventListener(
    'webglcontextlost',
    (event) => {
      event.preventDefault();
      gpu?.dispose();
      gpu = undefined;
      canvas.hidden = true;
      fallback.hidden = false;
      wake();
    },
    options,
  );
  canvas.addEventListener('webglcontextrestored', restore, options);

  // Use wall time for damping so high-refresh and standard displays feel the same.
  function draw(now: number): void {
    request = 0;
    // Cap the backing store while still following display and viewport changes.
    const dt = Math.min(0.05, (now - previous) / 1000),
      dpr = Math.min(window.devicePixelRatio || 1, !gpu && !mesh.nut ? 1 : 2);
    const width = Math.round(host.clientWidth * dpr),
      height = Math.round(host.clientHeight * dpr);
    if (!width || !height) return;
    if (!reduced && (auto || from || Math.abs(velocity) > 0.001 || now - strum < 2800))
      request = requestAnimationFrame(draw);
    if (!dirty && now - previous < (gpu ? 15 : 33)) return;
    previous = now;
    dirty = false;
    for (const layer of [canvas, fallback]) {
      if (layer.width !== width) layer.width = width;
      if (layer.height !== height) layer.height = height;
    }
    if (!pointers.size && !reduced) {
      yaw += velocity * dt;
      velocity *= Math.exp(-5.2 * dt);
    }
    // Cubic easing damps the camera to rest at each inspection stop.
    const target =
      mesh.nut ? cameraPose(preset, mesh.nut, width / height) : stagePose(id, preset);
    target.span /= zoom;
    target.yaw += yaw;
    target.pitch += pitch;
    // Skip the transition entirely when the player prefers reduced motion.
    const t = from && !reduced ? clamp((now - started) / 560, 0, 1) : 1;
    const ease = 1 - (1 - t) ** 3;
    current = { ...target };
    if (from && t < 1) {
      for (const key of ['span', 'roll', 'pitch', 'yaw', 'y'] as const)
        current[key] = from[key] + (target[key] - from[key]) * ease;
    } else from = undefined;
    // Keep the active string animation aligned with the preview attack.
    if (auto && !reduced) sway = Math.sin(now * 0.00051) * 0.099;
    // Pass one projection and playhead to either rendering backend.
    const frame: Frame = {
      mesh,
      finish,
      elapsed: Math.min(8, Math.max(0, (now - strum) / 1000)),
      width,
      height,
      rotation: orientation(current.yaw + sway, current.pitch, current.roll),
      focus: current.y,
      unit: height / current.span,
      platter: [0, 0, 0, 0],
    };
    // Fit the actual mesh under rotation, including the lower endpin and elevated cymbals.
    if (!mesh.nut) fitStage(frame);
    else {
      // Project the lowest edge so the guitar remains planted when it turns.
      let contact: Point = [width / 2, -Infinity];
      for (const [x, y] of mesh.parts[0]!.outline) {
        for (const z of [mesh.parts[0]!.bottom, 0.26]) {
          // Compare the front and back rims to find the lowest visible point.
          const p = project(frame, x, y, z);
          if (p[1] > contact[1]) contact = p;
        }
      }
      // The axis stays under the lower bout, avoiding lateral jumps between neighbouring contact vertices.
      const [axis] = project(frame, 0, -1.31, 0);
      frame.platter = [
        axis * 0.86 + width * 0.07,
        height - contact[1] - 0.032 * frame.unit,
        frame.unit * 2.95,
        frame.unit * 0.47,
      ];
    }
    if (gpu) gpu.draw(frame);
    else if (ctx) paint(ctx, frame);
  }

  // Preserve continuity across rapid changes and reset drag offsets for a repeatable preset.
  function camera(value: Camera): void {
    preset = value;
    // Take the shorter path back to the front even after several complete rotations.
    from = current && { ...current, yaw: Math.atan2(Math.sin(current.yaw), Math.cos(current.yaw)) };
    started = performance.now();
    yaw = pitch = velocity = 0;
    auto = true;
    zoom = 1;
    wake();
  }

  // Limit pinch and scroll zoom, preserving a useful minimum display size.
  function magnify(factor: number): void {
    zoom = clamp(zoom * factor, 0.72, 3.4);
    wake();
  }

  // Measure both captured fingers before and after a pinch movement.
  function distance(): number {
    // Use only the active pair so extra touches cannot reset the zoom.
    const [a, b] = pointers.values();
    return a && b ? Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY) : 0;
  }
  // Capture the drag even when a fingertip moves beyond the stage.
  host.addEventListener(
    'pointerdown',
    (event) => {
      if (event.button !== 0 || pointers.size >= 2) return;
      host.setPointerCapture(event.pointerId);
      pointers.set(event.pointerId, event);
      auto = false;
      velocity = 0;
      wake();
    },
    options,
  );
  // Use one contact for orbit and two for continuous zoom.
  host.addEventListener(
    'pointermove',
    (event) => {
      // Ignore hover and unrelated pointers, including a third finger.
      const last = pointers.get(event.pointerId);
      if (!last) return;
      // Take the original span before updating the moved contact.
      const before = distance();
      pointers.set(event.pointerId, event);
      if (pointers.size === 2) {
        if (before > 1) magnify(distance() / before);
        velocity = 0;
        return;
      }
      // Bound fling speed so a short movement cannot spin the instrument excessively.
      const delta = (event.clientX - last.clientX) * 0.009;
      yaw += delta;
      pitch = clamp(pitch + (event.clientY - last.clientY) * 0.006, -0.81, 0.81);
      velocity = clamp((delta * 1000) / Math.max(8, event.timeStamp - last.timeStamp), -4, 4);
      wake();
    },
    options,
  );
  // Release on cancellation too, preventing a stale finger from trapping a later drag.
  function release(event: PointerEvent): void {
    // Use the last movement time to distinguish a fling from a stationary release.
    const last = pointers.get(event.pointerId);
    if (!last) return;
    pointers.delete(event.pointerId);
    if (event.timeStamp - last.timeStamp > 90 || event.type === 'pointercancel') velocity = 0;
    wake();
  }
  for (const event of ['pointerup', 'pointercancel', 'lostpointercapture'] as const)
    host.addEventListener(event, release, options);
  // Normalise line and pixel deltas before applying exponential zoom.
  host.addEventListener(
    'wheel',
    (event) => {
      event.preventDefault();
      magnify(Math.exp(-event.deltaY * (event.deltaMode ? 0.042 : 0.0016)));
    },
    { ...options, passive: false },
  );
  // Observe the actual stage because the compact drawer can resize it independently of the window.
  const observer = new ResizeObserver(wake);
  observer.observe(host);
  window.addEventListener('resize', wake, options);
  // Reuse GPU buffers for a finish change and reset incompatible camera scales on a family change.
  function setModel(next: ShowcaseModel, color: Finish): void {
    if (next !== id) {
      id = next;
      mesh = buildShowcaseModel(id);
      strum = -Infinity;
      current = undefined;
      camera(preset);
    }
    finish = color;
    wake();
  }
  restore();
  return {
    camera,
    magnify,
    // Offer a discrete orbit without requiring a pointer drag or a two-finger gesture.
    turn() {
      from = current;
      started = performance.now();
      auto = false;
      velocity = 0;
      yaw += Math.PI / 4;
      wake();
    },
    select: setModel,
    setModel,
    // Expose an exact start instant for audio synchronisation.
    pluck(active = true) {
      strum = active ? performance.now() : -Infinity;
      wake();
    },
    // Return all browser and GL resources when the showroom closes.
    dispose() {
      events.abort();
      observer.disconnect();
      cancelAnimationFrame(request);
      gpu?.dispose();
      canvas.remove();
      fallback.remove();
    },
  };
}

/** From how high each is seen, from which side, and how it leans. */
const POSES: Partial<Record<ShowcaseModel, readonly [pitch: number, yaw: number, roll: number]>> = {
  grandPiano: [0.47, -0.29, 0],
  stagePiano: [0.47, -0.29, 0],
  organ: [0.47, -0.29, 0],
  synth: [0.47, -0.29, 0],
  vibraphone: [0.4, -0.4, 0],
  drumMachine: [0.72, -0.34, 0],
  drumKit: [0.34, -0.29, 0],
  trumpet: [0.14, -0.54, 0],
  mutedTrumpet: [0.14, -0.62, 0],
  saxophone: [0.1, -0.29, 0.1],
  flute: [0.3, -0.2, 0.36],
  studioMic: [0.12, -0.29, 0],
  violin: [0.09, -0.32, 0],
  viola: [0.09, -0.32, 0],
  cello: [0.09, -0.32, 0],
  uprightBass: [0.09, -0.32, 0],
};

// Present keys from above, bells from the open end and enclosures just off axis.
function stagePose(model: ShowcaseModel, preset: Camera): Pose {
  // These spans are magnification factors relative to the fitted projection.
  const [pitch, yaw, roll] = POSES[model] ?? [0.19, -0.29, 0];
  return {
    y: 0,
    span: preset === 'full' ? 1 : 0.66,
    roll,
    yaw: preset === 'headstock' ? 0.61 : yaw,
    pitch: preset === 'pickups' ? pitch + 0.28 : pitch,
  };
}

// Measure projected vertices instead of a rectangular box so a raised lid cannot shrink the whole piano.
function fitStage(frame: Frame): void {
  // The bounds use the same long lens as the shader and the canvas projection.
  const { mesh, width, height, rotation: m } = frame,
    points = mesh.positions;
  let horizontal = 0,
    vertical = 0,
    bottom = Infinity;
  for (let i = 0; i < points.length; i += 3) {
    // Always fit around the full instrument's pivot so detail stops can move the focus.
    const x = points[i]!,
      y = points[i + 1]!,
      z = points[i + 2]!;
    const lens = 1 - (x * m[2]! + y * m[5]! + z * m[8]!) / 24;
    const u = (x * m[0]! + y * m[3]! + z * m[6]!) / lens,
      v = (x * m[1]! + y * m[4]! + z * m[7]!) / lens;
    horizontal = Math.max(horizontal, Math.abs(u));
    vertical = Math.max(vertical, Math.abs(v));
    bottom = Math.min(bottom, v);
  }
  frame.unit *= Math.min((0.436 * width) / (height * horizontal), 0.427 / vertical);
  frame.platter = [
    width / 2,
    height / 2 + (bottom - 0.025) * frame.unit,
    horizontal * frame.unit * 1.04,
    vertical * frame.unit * 0.12,
  ];
}

// Rasterize the same indexed geometry with a software depth buffer when WebGL is unavailable.
function paintTriangles(ctx: CanvasRenderingContext2D, frame: Frame, colors: RGB[]): void {
  // Preserve the brushed deck already painted beneath the model.
  const { mesh, width, height, rotation: m, unit } = frame,
    { positions, normals, indices, materials } = mesh;
  const pixels = ctx.getImageData(0, 0, width, height),
    rgba = pixels.data,
    depth = new Float32Array(width * height);
  const screen = new Float32Array(positions.length),
    light = new Float32Array(materials.length);
  for (let i = 0; i < positions.length; i += 3) {
    // Reciprocal depth is linear in screen space, even across the large lid and baffle triangles.
    const x = positions[i]!,
      y = positions[i + 1]!,
      z = positions[i + 2]!;
    const inv = 1 / (1 - (x * m[2]! + y * m[5]! + z * m[8]!) / 24);
    screen[i] = width / 2 + (x * m[0]! + y * m[3]! + z * m[6]!) * unit * inv;
    screen[i + 1] = height / 2 - (x * m[1]! + y * m[4]! + z * m[7]!) * unit * inv;
    screen[i + 2] = inv;
    // A warm overhead key and a narrow specular strip make the curved metal readable.
    const a = normals[i]!,
      b = normals[i + 1]!,
      c = normals[i + 2]!;
    const nx = a * m[0]! + b * m[3]! + c * m[6]!,
      ny = a * m[1]! + b * m[4]! + c * m[7]!,
      nz = a * m[2]! + b * m[5]! + c * m[8]!;
    const metal = materials[i / 3] === MAT.brass || materials[i / 3] === MAT.metal;
    light[i / 3] =
      0.45 +
      0.61 * Math.max(0, -0.45 * nx + 0.62 * ny + 0.64 * nz) +
      (metal ? 0.77 : 0.21) * Math.max(0, nz - 0.2 * nx) ** 24;
  }
  for (let i = 0; i < indices.length; i += 3) {
    // Clip each triangle to the viewport before walking pixel centers.
    const a = 3 * indices[i]!,
      b = 3 * indices[i + 1]!,
      c = 3 * indices[i + 2]!;
    const x = screen[a]!,
      y = screen[a + 1]!,
      bx = screen[b]!,
      by = screen[b + 1]!,
      cx = screen[c]!,
      cy = screen[c + 1]!;
    const area = (by - cy) * (x - cx) + (cx - bx) * (y - cy);
    if (Math.abs(area) < 0.00001) continue;
    const left = Math.max(0, Math.ceil(Math.min(x, bx, cx))),
      right = Math.min(width - 1, Math.floor(Math.max(x, bx, cx)));
    const top = Math.max(0, Math.ceil(Math.min(y, by, cy))),
      bottom = Math.min(height - 1, Math.floor(Math.max(y, by, cy)));
    const rgb = colors[materials[c / 3]!]!;
    for (let py = top; py <= bottom; py++)
      for (let px = left; px <= right; px++) {
        // Interpolate illumination only at visible fragments inside all three edges.
        const u = ((by - cy) * (px - cx) + (cx - bx) * (py - cy)) / area,
          v = ((cy - y) * (px - cx) + (x - cx) * (py - cy)) / area,
          w = 1 - u - v;
        if (u < 0 || v < 0 || w < 0) continue;
        const at = py * width + px,
          z = u * screen[a + 2]! + v * screen[b + 2]! + w * screen[c + 2]!;
        if (z <= depth[at]!) continue;
        depth[at] = z;
        const intensity = 255 * (u * light[a / 3]! + v * light[b / 3]! + w * light[c / 3]!);
        rgba[4 * at] = intensity * rgb[0];
        rgba[4 * at + 1] = intensity * rgb[1];
        rgba[4 * at + 2] = intensity * rgb[2];
        rgba[4 * at + 3] = 255;
      }
  }
  ctx.putImageData(pixels, 0, 0);
}
