/** The planet on which the news happens. Each story is a beam of light: the more it matters, the taller and hotter.
 *
 * Drawn on a plain canvas. Country shapes are Natural Earth data (public domain), baked into world.json as
 * [name, [longitude, latitude], [[x, y, x, y, ...], ...]] in tenths of a degree, largest country first.
 * coasts.json has the same countries in more detail, [name, rings] in hundredths of a degree, fetched when somebody zooms in.
 * Daylight is real: the lit side faces where the sun stands now.
 */
import { heat } from "./heat.js";

const RAD = Math.PI / 180;
const STEP = 5 * RAD; // long borders are split up so that they bend with the surface
const shortest = (angle) => ((angle + 540) % 360 + 360) % 360 - 180;
/** Russia and Fiji cross the date line. Continued past 180 degrees their outline is an ordinary shape again. */
const unwrap = (flat) => {
  const out = [...flat];
  for (let i = 2; i < out.length; i += 2) out[i] = out[i - 2] + shortest((flat[i] - flat[i - 2]) / 10) * 10;
  // Antarctica's coast goes all the way round, so on a flat map its land runs down to the pole.
  if (Math.abs(out.at(-2) - out[0]) > 3400) out.push(out.at(-2), -900, out[0], -900);
  return out;
};
const still = matchMedia("(prefers-reduced-motion: reduce)");
let geometry;
let coasts;

const unit = (lon, lat) => [Math.cos(lat * RAD) * Math.sin(lon * RAD), Math.sin(lat * RAD), Math.cos(lat * RAD) * Math.cos(lon * RAD)];

function ring(flat) {
  const points = [];
  for (let i = 0; i < flat.length; i += 2) {
    const [x, y] = [flat[i] / 10, flat[i + 1] / 10];
    const [nx, ny] = [x + shortest(flat[(i + 2) % flat.length] / 10 - x), flat[(i + 3) % flat.length] / 10]; // never the long way round
    const parts = Math.max(1, Math.ceil(Math.max(Math.abs(nx - x), Math.abs(ny - y)) * RAD / STEP));
    const seam = Math.abs(x) > 179.8 && Math.abs(nx) > 179.8 && nx === x; // where the flat map was cut, not a border
    for (let k = 0; k < parts; k += 1) points.push(...unit(x + (nx - x) * k / parts, y + (ny - y) * k / parts), seam ? 1 : 0);
  }
  // The cone around it tells quickly whether it is in view
  const mid = [0, 0, 0];
  for (let i = 0; i < points.length; i += 4) for (let k = 0; k < 3; k += 1) mid[k] += points[i + k];
  const long = Math.hypot(...mid) || 1;
  for (let k = 0; k < 3; k += 1) mid[k] /= long;
  let wide = 1;
  for (let i = 0; i < points.length; i += 4) wide = Math.min(wide, points[i] * mid[0] + points[i + 1] * mid[1] + points[i + 2] * mid[2]);
  return { points: Float32Array.from(points), mid, wide: Math.acos(Math.max(-1, wide)) };
}

/** How wide a country looks on a planet of radius 1, from its middle to the furthest point of its main land. */
function spread(rings, centre) {
  const main = rings[0]?.points ?? [];
  let far = 1;
  for (let i = 0; i < main.length; i += 4) far = Math.min(far, main[i] * centre[0] + main[i + 1] * centre[1] + main[i + 2] * centre[2]);
  return far <= 0 ? 1 : Math.sqrt(Math.max(0, 1 - far * far));
}
function shape(outlines, centre) {
  const rings = outlines.map(ring);
  return { flat: outlines.map(unwrap), rings, size: spread(rings, centre) };
}

const get = (file) => fetch(new URL(file, import.meta.url)).then((r) => r.json());
export function loadWorld() {
  geometry ??= get("./world.json").then((rows) => rows.map(([name, at, outlines]) => {
    const centre = unit(...at);
    const far = shape(outlines, centre);
    return { name, at, centre, far, near: null, tiny: far.size < 0.02 };
  })).catch((error) => { geometry = undefined; throw error; });
  return geometry;
}
/** The detailed coasts. Without them the close-up is only less fine. */
function loadCoasts(countries) {
  coasts ??= get("./coasts.json").then((rows) => {
    const byName = new Map(countries.map((c) => [c.name, c]));
    for (const [name, outlines] of rows) { const c = byName.get(name); if (c) c.near = shape(outlines.map((r) => r.map((v) => v / 10)), c.centre); }
  }).catch(() => { coasts = undefined; });
  return coasts;
}

/** Lines of longitude and latitude, 15 degrees apart */
const grid = [];
for (let lon = -180; lon < 180; lon += 15) grid.push(Array.from({ length: 51 }, (_, i) => unit(lon, -75 + i * 3)));
for (let lat = -75; lat <= 75; lat += 15) grid.push(Array.from({ length: 121 }, (_, i) => unit(-180 + i * 3, lat)));

/** Where the sun is overhead now. Good to about a degree. */
function sun(now = new Date()) {
  const day = (now - Date.UTC(now.getUTCFullYear(), 0, 0)) / 86_400_000;
  const angle = (2 * Math.PI * (day - 81)) / 365.24;
  const minutes = 9.87 * Math.sin(2 * angle) - 7.53 * Math.cos(angle) - 1.5 * Math.sin(angle);
  const hours = now.getUTCHours() + now.getUTCMinutes() / 60 + minutes / 60;
  return unit(-15 * (hours - 12), 23.44 * Math.sin(angle));
}

const inside = (x, y, flat) => {
  let hit = false;
  for (let i = 0, j = flat.length - 2; i < flat.length; j = i, i += 2) {
    if ((flat[i + 1] > y) !== (flat[j + 1] > y) && x < ((flat[j] - flat[i]) * (y - flat[i + 1])) / (flat[j + 1] - flat[i + 1]) + flat[i]) hit = !hit;
  }
  return hit;
};
const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2);

const MOST = 8; // times closer, enough to put a finger on Luxembourg
/** From how close a country still fits in view. */
const closest = (country) => Math.max(1, Math.min(MOST, 0.75 / (country.far.size || 0.01)));
const LABEL = (size) => `640 ${size}px Archivo, "Helvetica Neue", Arial, sans-serif`;
/** A long name goes on two lines, split near its middle. */
function lines(name) {
  const gaps = [...name.matchAll(/ /g)].map((m) => m.index);
  if (name.length < 13 || !gaps.length) return [name];
  const at = gaps.reduce((a, b) => (Math.abs(b - name.length / 2) < Math.abs(a - name.length / 2) ? b : a));
  return [name.slice(0, at), name.slice(at + 1)];
}

export class Globe {
  /** `fit` says where the planet sits: (width, height) => {x, y, r}, and for a planet that can come closer also `to`, where
   *  its middle moves, and `fade`, how many pixels at the top, right and bottom stay free for words.
   *  `onpick(country)` is called on a tap. */
  constructor(canvas, { fit, onpick, onzoom, tilt = 0 } = {}) {
    Object.assign(this, { canvas, fit, onpick, onzoom, tilt, lon: 20, lat: 12, zoom: 1, grow: 1, pulse: 0, beams: [], tint: new Map(), active: null, countries: [], visible: false, spin: 0, roll: 0 });
    this.ctx = canvas.getContext("2d");
    this.frame = this.frame.bind(this);
    new ResizeObserver(() => this.resize()).observe(canvas);
    new IntersectionObserver(([entry]) => { this.visible = entry.isIntersecting; if (this.visible) this.wake(); }).observe(canvas);
    document.addEventListener("visibilitychange", () => { if (!document.hidden) this.wake(); });
    loadWorld().then((countries) => {
      this.countries = countries;
      this.byName = new Map(countries.filter((c) => c.name).map((c) => [c.name, c]));
      if (this.pending) this.show(this.pending);
      if (this.wanted !== undefined) this.focus(...this.wanted);
      canvas.dataset.ready = "true";
      this.wake();
    }).catch(() => { canvas.hidden = true; }); // the news works without its planet
    if (onpick) this.listen();
  }

  resize() {
    const box = this.canvas.getBoundingClientRect();
    if (!box.width) return;
    const scale = Math.min(2, devicePixelRatio || 1);
    Object.assign(this, { width: box.width, height: box.height, scale });
    this.canvas.width = Math.round(box.width * scale);
    this.canvas.height = Math.round(box.height * scale);
    this.draw();
  }

  /** stories: [{id, countries, score}]. The first ten get a beam, all of them colour their countries. */
  show(stories) {
    if (!this.byName) { this.pending = stories; return; }
    this.pending = null;
    this.tint = new Map();
    for (const { countries, score } of stories) for (const name of countries.slice(0, 2)) this.tint.set(name, Math.max(this.tint.get(name) ?? 0, score));
    const used = new Map();
    this.beams = stories.slice(0, 10).flatMap((story) => {
      const country = this.byName.get(story.countries[0]);
      if (!country) return [];
      const n = used.get(country.name) ?? 0;
      used.set(country.name, n + 1); // several stories from one country stand side by side
      const turn = n * 2.4;
      return [{ id: story.id, at: country.at, aside: n ? [5 * Math.cos(turn) * Math.sqrt(n), 4 * Math.sin(turn) * Math.sqrt(n)] : [0, 0], score: story.score }];
    });
    this.rise();
  }

  rise() {
    if (still.matches) { this.grow = 1; this.wake(); return; }
    this.grow = 0;
    this.riseFrom = performance.now();
    this.wake();
  }

  /** Turn to a country. Without one the planet drifts slowly. */
  focus(name, id = null, score = 70) {
    if (!this.byName) { this.wanted = [name, id, score]; return; }
    const country = this.byName.get(name);
    const same = this.active?.name === name && this.active?.id === id;
    this.active = country ? { name, id, score, country } : null;
    if (same) return;
    this.spin = this.roll = 0;
    this.moved = false;
    if (!country) { this.turn = null; this.wake(); return; }
    // A story is shown from afar. A place keeps the distance the reader chose, unless it is too big for that.
    const zoom = id ? 1 : Math.min(this.turn?.zoom ?? this.zoom, closest(country));
    this.fly(...this.middle(zoom), zoom);
  }

  /** What to put in the middle of the view: the chosen country, until the reader turns away from it. */
  middle(zoom) {
    const { lean } = this.seat(zoom);
    if (!this.active || this.moved) return [this.lon, this.lat + this.seat(this.zoom).lean - lean];
    const [lon, lat] = this.active.country.at;
    return [lon, lat + (Math.max(-38, Math.min(48, lat)) + this.tilt - lat) / zoom ** 2 - lean]; // from afar it looks better a little off the middle
  }

  fly(lon, lat, zoom) {
    const to = this.between(lat, zoom);
    this.spin = this.roll = 0;
    if (still.matches) { Object.assign(this, { lon, lat: to, zoom, turn: null }); this.draw(); this.wake(); return; }
    const by = [shortest(lon - this.lon), to - this.lat];
    this.turn = { from: [this.lon, this.lat, this.zoom], by, zoom, start: performance.now(), time: 550 + Math.min(900, Math.hypot(...by) * 7) };
    this.pulse = performance.now();
    this.wake();
  }

  /** Where the planet sits when it is this close. First it grows while its horizon stays in view, then we dive to the surface,
   *  and the place we look at is in the middle of the room there is. `lean` is how far below that place the planet's own middle is. */
  seat(zoom) {
    if (!this.width) return { lean: 0 }; // asked to turn before the page has given it a size
    const t = Math.max(0, Math.min(1, (zoom - 1.6) / 1.8));
    const dive = t * t * (3 - 2 * t);
    const { x, y, r, to = { x, y }, fade = {} } = this.fit(this.width, this.height, dive);
    const near = 1 - 1 / zoom;
    const sink = r * (zoom - 1) * (1 - dive);
    return { cx: x + (to.x - x) * near, cy: y + (to.y - y) * near + sink, r, R: r * zoom, fade, dive, lean: Math.asin(Math.min(1, sink / (r * zoom))) / RAD };
  }

  /** How far the planet tips over: enough to see every country, never upside down. From close by you see less, so it tips further. */
  between(lat, zoom) {
    const { lean } = this.seat(zoom);
    return Math.max(30 / zoom - 90 - lean, Math.min(90 - 20 / zoom - lean, lat));
  }

  /** One step closer or further away, for the buttons. */
  step(times) {
    const zoom = Math.max(1, Math.min(MOST, (this.turn?.zoom ?? this.zoom) * times));
    this.fly(...this.middle(zoom), zoom);
  }

  wake() {
    if (this.running || !this.visible || document.hidden) return;
    this.running = true;
    requestAnimationFrame(this.frame);
  }

  frame(now) {
    let busy = false;
    if (this.turn) {
      const t = Math.min(1, (now - this.turn.start) / this.turn.time);
      const k = ease(Math.max(0, t));
      this.lon = this.turn.from[0] + this.turn.by[0] * k;
      this.lat = this.turn.from[1] + this.turn.by[1] * k;
      this.zoom = this.turn.from[2] * (this.turn.zoom / this.turn.from[2]) ** k;
      if (t >= 1) { this.turn = null; this.pulse = now; }
      busy = true;
    } else if (this.held) {
      busy = true;
    } else if (Math.hypot(this.spin, this.roll) > 0.02 / this.zoom) {
      this.lon -= this.spin;
      this.lat = this.between(this.lat + this.roll, this.zoom);
      this.spin *= 0.94;
      this.roll *= 0.94;
      busy = true;
    } else if (!this.active && !this.moved && this.zoom === 1 && !still.matches) { // never while somebody is aiming at a country
      this.lon -= 0.05;
      busy = true;
    }
    if (this.grow < 1) { this.grow = Math.min(1, Math.max(0, (now - this.riseFrom) / 1400)); busy = true; }
    if (this.active && !still.matches && now - this.pulse < 4200) busy = true;
    this.draw(now);
    this.running = busy && this.visible && !document.hidden;
    if (this.running) requestAnimationFrame(this.frame);
  }

  draw(now = performance.now()) {
    const { ctx, width, height } = this;
    if (!width) return;
    Object.assign(this, this.seat(this.zoom));
    const { cx, cy, r, R, zoom } = this;
    if (zoom !== this.told) { this.told = zoom; this.onzoom?.(zoom, MOST, this.dive); }
    if (zoom > 1 && this.countries.length) loadCoasts(this.countries).then(() => this.wake());
    const [sl, cl, sp, cp] = [Math.sin(this.lon * RAD), Math.cos(this.lon * RAD), Math.sin(this.lat * RAD), Math.cos(this.lat * RAD)];
    // Turn a point on the unit sphere so that the middle of the view faces the reader: right, up, towards.
    const see = ([x, y, z]) => { const a = x * cl - z * sl; const b = x * sl + z * cl; return [a, y * cp - b * sp, y * sp + b * cp]; };
    ctx.setTransform(this.scale, 0, 0, this.scale, 0, 0);
    ctx.clearRect(0, 0, width, height);

    const dark = document.documentElement.dataset.mode !== "light";
    const light = see(sun());
    const flat = Math.hypot(light[0], light[1]) || 1;
    const [dx, dy] = [light[0] / flat, -light[1] / flat];

    // Air: a glow that is stronger on the side of the sun
    const air = ctx.createRadialGradient(cx + dx * r * 0.06, cy + dy * r * 0.06, R - r * 0.06, cx + dx * r * 0.05, cy + dy * r * 0.05, R + r * 0.22);
    air.addColorStop(0, dark ? "rgba(188,120,255,.5)" : "rgba(140,80,220,.42)");
    air.addColorStop(0.3, dark ? "rgba(160,90,240,.17)" : "rgba(150,90,230,.14)");
    air.addColorStop(1, "rgba(150,90,240,0)");
    ctx.fillStyle = air;
    ctx.beginPath(); ctx.arc(cx, cy, R + r * 0.22, 0, 7); ctx.fill();

    // The sea, deeper away from the sun
    const sea = ctx.createRadialGradient(cx + dx * R * 0.45, cy + dy * R * 0.45, 0, cx, cy, R * 1.2);
    sea.addColorStop(0, "#47247a"); sea.addColorStop(0.5, "#33184f"); sea.addColorStop(1, "#25103c");
    ctx.save();
    ctx.beginPath(); ctx.arc(cx, cy, R, 0, 7); ctx.fillStyle = sea; ctx.fill(); ctx.clip();
    this.drawGrid(ctx, see);

    // Only what is in view. From close by that is a small part of the planet.
    const eye = unit(this.lon, this.lat);
    const view = Math.asin(Math.min(1, Math.hypot(Math.max(cx, width - cx), Math.max(cy, height - cy)) / R));
    const borders = new Path2D();
    const land = new Path2D();
    const seen = [];
    for (const country of this.countries) {
      const { rings, size } = this.shapeOf(country);
      const path = new Path2D();
      let any = false;
      for (const { points, mid, wide } of rings) {
        const angle = view + wide;
        if (angle < Math.PI && mid[0] * eye[0] + mid[1] * eye[1] + mid[2] * eye[2] < Math.cos(angle)) continue;
        any = this.trace(path, borders, points, sl, cl, sp, cp) || any;
      }
      const dot = country.name && zoom > 1.2 && size * R < 4 && this.dot(path, borders, see(country.centre));
      if (!any && !dot) continue;
      land.addPath(path);
      seen.push({ country, path, dot });
    }
    // Shallow water shines along the coasts
    ctx.lineJoin = "round";
    ctx.strokeStyle = "rgba(168,120,255,.1)";
    for (const wide of [0.044, 0.026, 0.011]) { ctx.lineWidth = r * wide * Math.sqrt(zoom); ctx.stroke(land); }
    const ground = ctx.createLinearGradient(cx - dx * R, cy - dy * R, cx + dx * R, cy + dy * R);
    ground.addColorStop(0, "#5d3d80"); ground.addColorStop(1, "#7c57a4");
    for (const { country, path, dot } of seen) {
      const score = this.tint.get(country.name);
      const chosen = this.active?.name === country.name;
      ctx.fillStyle = dot ? "#b79ad8" : ground; // a dot has to stand out from the land around it
      ctx.fill(path);
      if (chosen || score !== undefined) {
        ctx.globalAlpha = chosen ? 1 : 0.2 + 0.4 * Math.min(1, Math.max(0, (score - 20) / 55));
        ctx.fillStyle = heat(chosen ? this.active.score : score, true);
        ctx.fill(path);
        ctx.globalAlpha = 1;
      }
    }
    ctx.strokeStyle = "rgba(43,20,68,.75)";
    ctx.lineWidth = Math.max(0.6, r / 520) * Math.sqrt(zoom);
    ctx.stroke(borders);
    ctx.restore();

    // Night, lighter from close by because there you want to see the borders, and a little shine where the sun stands
    const shade = ctx.createLinearGradient(cx - dx * R, cy - dy * R, cx + dx * R, cy + dy * R);
    for (let i = 0; i <= 12; i += 1) {
      const t = i / 6 - 1;
      const lit = t * flat + Math.sqrt(Math.max(0, 1 - t * t)) * light[2];
      const night = Math.min(1, Math.max(0, 0.5 - lit * 2.2));
      shade.addColorStop(i / 12, `rgba(16,5,28,${(night * (0.12 + 0.5 / zoom)).toFixed(3)})`);
    }
    ctx.fillStyle = shade;
    ctx.beginPath(); ctx.arc(cx, cy, R + 0.5, 0, 7); ctx.fill();
    const edge = ctx.createRadialGradient(cx, cy, R - r * 0.28, cx, cy, R);
    edge.addColorStop(0, "rgba(190,130,255,0)");
    edge.addColorStop(0.85, "rgba(190,130,255,.10)");
    edge.addColorStop(1, "rgba(226,190,255,.42)");
    ctx.fillStyle = edge;
    ctx.beginPath(); ctx.arc(cx, cy, R, 0, 7); ctx.fill();

    this.drawBeams(ctx, see, now);
    this.drawNames(ctx, see, seen);
    this.clearRoom(ctx);
  }

  shapeOf(country) { return (this.zoom > 1.4 && country.near) || country.far; }

  drawGrid(ctx, see) {
    const { cx, cy, R } = this;
    ctx.beginPath();
    for (const line of grid) {
      let pen = false;
      for (const point of line) {
        const [x, y, z] = see(point);
        if (z > 0) { if (pen) ctx.lineTo(cx + x * R, cy - y * R); else ctx.moveTo(cx + x * R, cy - y * R); }
        pen = z > 0;
      }
    }
    ctx.strokeStyle = "rgba(196,160,255,.09)";
    ctx.lineWidth = 1;
    ctx.stroke();
  }

  /** From close by the countries have their names, large ones first, and never one on top of another. */
  drawNames(ctx, see, seen) {
    const { cx, cy, R, zoom, width, height } = this;
    const strong = Math.min(1, (zoom - 1.3) / 0.35);
    if (strong <= 0) return;
    const taken = [];
    const { top = 0, bottom = 0 } = this.fade;
    const clear = this.dive > 0 ? top + 14 : 0; // no names in the mist behind the words
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.lineJoin = "round";
    const mine = seen.filter((one) => one.country.name === this.active?.name); // the chosen one always has its name
    for (const { country, dot } of [...mine, ...seen.filter((one) => !mine.includes(one))]) {
      if (!country.name) continue;
      const [x, y, z] = see(country.centre);
      if (z < 0.25) continue;
      const room = 2 * country.far.size * R * z;
      const size = Math.round(Math.max(11, Math.min(17, 9 + room / 45)));
      const words = lines(country.name);
      ctx.font = LABEL(size);
      const wide = Math.max(...words.map((word) => ctx.measureText(word).width));
      const small = wide > room * 1.15;
      if (small && zoom < 4) continue; // it does not fit yet
      const high = words.length * size * 1.1;
      const [mx, my] = [cx + x * R, cy - y * R];
      const off = country.far.size * R * 0.8;
      const [down, aside] = [Math.max(dot ? 7 : 5, off) + high / 2, Math.max(dot ? 8 : 5, off * 0.7) + wide / 2];
      // A country that is smaller than its name has it beside it, on the first side with room
      const beside = [[0, down], [aside, 0], [-aside, 0], [0, -down]];
      const spot = (small ? beside : country.far.size < 0.055 && zoom > 4 ? [[0, 0], [-aside, 0], [aside, 0]] : [[0, 0]]).map(([dx, dy]) => [mx + dx, my + dy]).find(([px, py]) => {
        const box = [px - wide / 2 - 3, py - high / 2 - 1, px + wide / 2 + 3, py + high / 2 + 1];
        if (box[2] < 0 || box[0] > width || box[1] < clear || box[3] > height - bottom * 0.5) return false;
        if (taken.some((b) => box[0] < b[2] && box[2] > b[0] && box[1] < b[3] && box[3] > b[1])) return false;
        return taken.push(box);
      });
      if (!spot) continue;
      const [px, py] = spot;
      ctx.globalAlpha = strong * (this.active && this.active.name !== country.name ? 0.72 : 1);
      ctx.strokeStyle = "rgba(34,14,56,.62)";
      ctx.lineWidth = 3;
      ctx.fillStyle = "#f8f2fd";
      words.forEach((word, i) => {
        const at = py + (i - (words.length - 1) / 2) * size * 1.1;
        ctx.strokeText(word, px, at);
        ctx.fillText(word, px, at);
      });
    }
    ctx.globalAlpha = 1;
  }

  /** The large planet melts away where there are words to read. */
  clearRoom(ctx) {
    const { width, height, zoom, fade: { top = 0, right = 0, bottom = 0 } } = this;
    const strong = Math.min(1, (zoom - 1) / 0.5);
    if (strong <= 0) return;
    ctx.globalCompositeOperation = "destination-out";
    const wipe = (x0, y0, x1, y1, stops, much = strong) => {
      const mist = ctx.createLinearGradient(x0, y0, x1, y1);
      for (const [at, alpha] of stops) mist.addColorStop(at, `rgba(0,0,0,${alpha * much})`);
      ctx.fillStyle = mist;
      ctx.fillRect(0, 0, width, height);
    };
    if (top) wipe(0, 0, 0, top + 60, [[0, 1], [(top - 24) / (top + 60), 0.95], [top / (top + 60), 0.8], [1, 0]], this.dive); // until then the horizon is below the words
    if (right) wipe(width - right, 0, width, 0, [[0, 0], [0.6, 1], [1, 1]]);
    if (bottom) wipe(0, height - bottom, 0, height, [[0, 0], [0.55, 0.75], [1, 1]]);
    ctx.globalCompositeOperation = "source-over";
  }

  /** Island states and city states are too small for the map. From close by they are a dot, so that there is something to tap. */
  dot(path, borders, [x, y, z]) {
    if (z <= 0) return false;
    const [px, py, size] = [this.cx + x * this.R, this.cy - y * this.R, 1 + 1.3 * Math.sqrt(this.zoom)];
    path.arc(px, py, size, 0, 7);
    borders.moveTo(px + size, py);
    borders.arc(px, py, size, 0, 7);
    return true;
  }

  trace(path, borders, points, sl, cl, sp, cp) {
    const { cx, cy, R: r } = this;
    const n = points.length;
    let front = false;
    for (let i = 0; i < n; i += 4) {
      const b = points[i] * sl + points[i + 2] * cl;
      if (points[i + 1] * sp + b * cp > 0) { front = true; break; }
    }
    if (!front) return false;
    let before = null; // the angle on the rim when the last point was behind the planet
    let pen = false;
    for (let i = 0; i <= n; i += 4) {
      const j = i % n;
      const b = points[j] * sl + points[j + 2] * cl;
      let x = points[j] * cl - points[j + 2] * sl;
      let y = points[j + 1] * cp - b * sp;
      const behind = points[j + 1] * sp + b * cp <= 0;
      if (behind) {
        const angle = Math.atan2(-y, x);
        if (before !== null) {
          let by = angle - before;
          if (by > Math.PI) by -= 2 * Math.PI; else if (by < -Math.PI) by += 2 * Math.PI;
          path.arc(cx, cy, r, before, before + by, by < 0); // along the rim, never across the planet
        }
        before = angle;
        x = Math.cos(angle); y = -Math.sin(angle);
      }
      const [px, py] = [cx + x * r, cy - y * r];
      if (i === 0) path.moveTo(px, py); else path.lineTo(px, py);
      if (behind) pen = false;
      else {
        if (pen) borders.lineTo(px, py); else borders.moveTo(px, py);
        pen = !points[j + 3];
        before = null;
      }
    }
    path.closePath();
    return true;
  }

  drawBeams(ctx, see, now) {
    const { cx, cy, r, R, zoom } = this;
    const grow = 1 - (1 - this.grow) ** 3;
    const beams = this.beams.map((beam) => ({ ...beam, seen: see(unit(beam.at[0] + beam.aside[0] / zoom, beam.at[1] + beam.aside[1] / zoom)) })).sort((a, b) => a.seen[2] - b.seen[2]);
    for (const { id, score, seen: [x, y, z] } of beams) {
      const chosen = this.active?.id === id;
      const dim = this.active?.id && !chosen ? 0.45 : 1;
      const high = (0.05 + 0.4 * Math.max(0, (score - 40) / 40) ** 1.3) * grow;
      if (z < 0 && Math.hypot(x, y) * (1 + high / zoom) < 1) continue; // behind the planet
      const [ax, ay, bx, by] = [cx + x * R, cy - y * R, cx + x * (R + high * r), cy - y * (R + high * r)];
      const colour = heat(score, true);
      const wide = Math.max(2, r / (chosen ? 75 : 115));
      const line = ctx.createLinearGradient(ax, ay, bx + 0.01, by);
      line.addColorStop(0, `${colour}33`);
      line.addColorStop(1, colour);
      ctx.globalAlpha = (z < 0 ? 0.3 : 1) * dim;
      ctx.lineCap = "round";
      ctx.strokeStyle = line;
      ctx.lineWidth = wide;
      ctx.beginPath(); ctx.moveTo(ax, ay); ctx.lineTo(bx, by); ctx.stroke();
      const glow = ctx.createRadialGradient(bx, by, 0, bx, by, wide * (chosen ? 7 : 4));
      glow.addColorStop(0, `${colour}cc`); glow.addColorStop(0.25, `${colour}55`); glow.addColorStop(1, `${colour}00`);
      ctx.fillStyle = glow;
      ctx.beginPath(); ctx.arc(bx, by, wide * (chosen ? 7 : 4), 0, 7); ctx.fill();
      ctx.fillStyle = "#fff6e6";
      ctx.beginPath(); ctx.arc(bx, by, wide * (chosen ? 1.1 : 0.7), 0, 7); ctx.fill();
      ctx.globalAlpha = 1;
    }
    if (!this.active) return;
    const beam = this.beams.find((one) => one.id === this.active.id);
    const [x, y, z] = see(beam && zoom === 1 ? unit(beam.at[0] + beam.aside[0], beam.at[1] + beam.aside[1]) : this.active.country.centre);
    if (z <= 0) return;
    const age = (now - this.pulse) / 1400;
    ctx.strokeStyle = "#fff6e6";
    ctx.lineWidth = Math.max(1.2, r / 260);
    for (const t of still.matches ? [0.35] : age < 3 ? [age % 1] : [0.35]) {
      ctx.globalAlpha = still.matches || age >= 3 ? 0.55 : 1 - t;
      const size = r * (0.03 + 0.13 * t);
      const angle = Math.atan2(-y, x);
      ctx.beginPath(); ctx.ellipse(cx + x * R, cy - y * R, size * Math.max(0.15, z), size, angle, 0, 7); ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  /** The longitude and latitude at a point on the screen. With `firm`, a point beside the planet counts as its edge. */
  placeAt(px, py, firm = false) {
    const box = this.canvas.getBoundingClientRect();
    let [x, y] = [px - box.left - this.cx, box.top + this.cy - py];
    const out = Math.hypot(x, y) / (this.R * 0.97);
    if (firm && out > 1) { x /= out; y /= out; } else if (Math.hypot(x, y) > this.R) return null;
    x /= this.R; y /= this.R;
    const z = Math.sqrt(1 - x * x - y * y);
    const [sp, cp] = [Math.sin(this.lat * RAD), Math.cos(this.lat * RAD)];
    return [shortest(this.lon + Math.atan2(x, z * cp - y * sp) / RAD), Math.asin(y * cp + z * sp) / RAD];
  }

  /** Turns the planet until `place` is at this point on the screen. */
  hold([lon, lat], px, py) {
    for (let i = 0; i < 5; i += 1) {
      const now = this.placeAt(px, py, true);
      this.lon += shortest(lon - now[0]);
      this.lat = this.between(this.lat + lat - now[1], this.zoom);
    }
  }

  zoomAt(place, px, py, zoom) {
    this.zoom = Math.max(1, Math.min(MOST, zoom));
    this.turn = null;
    this.moved = true;
    Object.assign(this, this.seat(this.zoom));
    this.hold(place, px, py);
    this.wake();
  }

  countryAt(px, py) {
    const place = this.placeAt(px, py);
    if (!place) return null;
    const [lon, lat] = place;
    const near = (c) => Math.hypot(shortest(c.at[0] - lon) * Math.cos(lat * RAD), c.at[1] - lat);
    const under = this.countries.findLast((c) => this.shapeOf(c).flat.some((flat) => [0, 3600, -3600].some((turn) => inside(lon * 10 + turn, lat * 10, flat))));
    // A finger is wider than a small country, and covers less of the planet from close by. In the sea it finds the nearest coast.
    // On land a tiny country wins from its neighbour when the tap is closest to its middle, but only from as close as you can see it.
    const reach = under ? (this.zoom > 1.2 ? Math.min(2, 12 / (this.R * RAD)) : 0) : Math.min(3, 22 / (this.R * RAD));
    const close = this.countries.filter((c) => c.name && near(c) < reach && (!under || (c.tiny && near(c) < near(under)))).sort((a, b) => near(a) - near(b))[0];
    return (close ?? under)?.name || null;
  }

  /** A finger on the planet turns it, in every direction. Two fingers bring it closer. A finger beside it scrolls the page. */
  listen() {
    const { canvas } = this;
    const fingers = new Map();
    let from = null;
    let pinch = null;
    let tapped = null;
    let grabbed = false;
    const on = ({ clientX, clientY }) => { const box = canvas.getBoundingClientRect(); return Math.hypot(clientX - box.left - this.cx, clientY - box.top - this.cy) < this.R; };
    const grip = () => { const [a, b] = [...fingers.values()]; return { x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2, wide: Math.max(20, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)) }; };
    const begin = (event, moved) => { from = { id: event.pointerId, x: event.clientX, y: event.clientY, lon: this.lon, lat: this.lat, last: event, top: scrollY, moved }; };
    canvas.addEventListener("touchstart", ({ targetTouches }) => { grabbed = [...targetTouches].some(on); }, { passive: true });
    canvas.addEventListener("touchmove", (event) => { if (grabbed && event.cancelable) event.preventDefault(); }, { passive: false });
    canvas.addEventListener("pointerdown", (event) => {
      if (event.isPrimary) { fingers.clear(); pinch = null; } // the first finger: whatever we missed before is over
      if (event.button || fingers.size > 1) return;
      fingers.set(event.pointerId, event);
      this.spin = this.roll = 0;
      this.held = true;
      if (fingers.size === 1) { begin(event, false); return; }
      const { x, y, wide } = grip();
      from = tapped = null;
      pinch = { place: this.placeAt(x, y, true), zoom: this.zoom, wide };
    });
    canvas.addEventListener("pointermove", (event) => {
      if (fingers.has(event.pointerId)) fingers.set(event.pointerId, event);
      if (pinch) {
        const { x, y, wide } = grip();
        this.zoomAt(pinch.place, x, y, pinch.zoom * wide / pinch.wide);
        return;
      }
      if (!from) {
        if (event.pointerType === "mouse") canvas.style.cursor = this.countryAt(event.clientX, event.clientY) ? "pointer" : "";
        return;
      }
      if (event.pointerId !== from.id) return;
      const [x, y] = [event.clientX - from.x, event.clientY - from.y];
      if (!from.moved && Math.hypot(x, y) < 6) return;
      if (!from.moved) { from.moved = true; canvas.setPointerCapture(event.pointerId); canvas.style.cursor = "grabbing"; }
      this.turn = null;
      this.moved = true;
      const degrees = 1 / (this.R * RAD);
      const narrow = 1 / (1 + (Math.max(0.15, Math.cos(this.lat * RAD)) - 1) * (1 - 1 / this.zoom)); // near the poles a degree east is a short way
      this.lon = from.lon - x * degrees * narrow;
      const wanted = from.lat + y * degrees;
      this.lat = this.between(wanted, this.zoom);
      // At its top or bottom the planet stops, and the rest of the swipe moves the page.
      if (grabbed) scrollTo({ top: from.top - (wanted - this.lat) / degrees, behavior: "instant" });
      this.spin = (event.clientX - from.last.clientX) * degrees * narrow;
      this.roll = (event.clientY - from.last.clientY) * degrees;
      from.last = event;
      this.wake();
    });
    const tap = (event) => {
      const again = tapped && event.timeStamp - tapped.time < 350 && Math.hypot(event.clientX - tapped.x, event.clientY - tapped.y) < 30;
      if (again) { // the second of two quick taps comes closer, and from the closest view goes back
        const now = this.turn?.zoom ?? this.zoom;
        this.moved = true;
        const zoom = now > MOST * 0.9 ? 1 : Math.min(MOST, now * 2.5);
        this.fly(tapped.place[0], tapped.place[1] - this.seat(zoom).lean, zoom);
        tapped = null;
        return;
      }
      const place = this.placeAt(event.clientX, event.clientY);
      tapped = place && { place, time: event.timeStamp, x: event.clientX, y: event.clientY };
      const name = this.countryAt(event.clientX, event.clientY);
      if (name) this.onpick(name);
    };
    const end = (event) => {
      if (!fingers.delete(event.pointerId)) return;
      if (pinch) { // the finger that stays goes on turning
        pinch = null;
        const [left] = fingers.values();
        if (left) begin(left, true);
        return;
      }
      if (fingers.size || !from) return;
      const { moved, last } = from;
      from = null;
      this.held = false;
      canvas.style.cursor = "";
      if (!moved && event.type === "pointerup") tap(event);
      if (still.matches || event.timeStamp - last.timeStamp > 90) this.spin = this.roll = 0; // held still before letting go
      this.wake();
    };
    canvas.addEventListener("pointerup", end);
    canvas.addEventListener("pointercancel", end);
    canvas.addEventListener("wheel", (event) => { // pinching a trackpad; an ordinary wheel scrolls the page
      if (!event.ctrlKey || !on(event)) return;
      event.preventDefault();
      this.zoomAt(this.placeAt(event.clientX, event.clientY, true), event.clientX, event.clientY, this.zoom * Math.exp(-event.deltaY * (event.deltaMode ? 0.05 : 0.01)));
    }, { passive: false });
  }
}
