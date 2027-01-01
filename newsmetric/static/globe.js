/** The planet on which the news happens. Each story is a beam of light: the more it matters, the taller and hotter.
 *
 * Drawn on a plain canvas. Country shapes are Natural Earth data (public domain), baked into world.json as
 * [name, [longitude, latitude], [[x, y, x, y, ...], ...]] in tenths of a degree, largest country first.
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
  return out;
};
const still = matchMedia("(prefers-reduced-motion: reduce)");
let geometry;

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
  return Float32Array.from(points);
}

export function loadWorld() {
  geometry ??= fetch(new URL("./world.json", import.meta.url)).then((r) => r.json()).then((rows) => rows.map(([name, at, rings]) => ({
    name, at, flat: rings.map(unwrap), rings: rings.map(ring), centre: unit(...at),
  }))).catch((error) => { geometry = undefined; throw error; });
  return geometry;
}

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

/** How far the planet tips over: enough to see every country, never upside down. */
const between = (lat) => Math.max(-60, Math.min(70, lat));

export class Globe {
  /** `fit` says where the planet sits: (width, height) => {x, y, r}. `onpick(country)` is called on a tap. */
  constructor(canvas, { fit, onpick, tilt = 0 } = {}) {
    Object.assign(this, { canvas, fit, onpick, tilt, lon: 20, lat: 12, grow: 1, pulse: 0, beams: [], tint: new Map(), active: null, countries: [], visible: false, spin: 0, roll: 0 });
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
      const [lon, lat] = [country.at[0] + (n ? 5 * Math.cos(turn) * Math.sqrt(n) : 0), country.at[1] + (n ? 4 * Math.sin(turn) * Math.sqrt(n) : 0)];
      return [{ id: story.id, at: unit(lon, lat), score: story.score }];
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
    if (!country) { this.turn = null; this.wake(); return; }
    const to = [country.at[0], Math.max(-38, Math.min(48, country.at[1])) + this.tilt];
    if (still.matches) { [this.lon, this.lat] = to; this.wake(); return; }
    const far = Math.hypot(shortest(to[0] - this.lon), to[1] - this.lat);
    this.turn = { from: [this.lon, this.lat], by: [shortest(to[0] - this.lon), to[1] - this.lat], start: performance.now(), time: 550 + Math.min(900, far * 7) };
    this.pulse = performance.now();
    this.wake();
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
      if (t >= 1) { this.turn = null; this.pulse = now; }
      busy = true;
    } else if (this.held) {
      busy = true;
    } else if (Math.hypot(this.spin, this.roll) > 0.02) {
      this.lon -= this.spin;
      this.lat = between(this.lat + this.roll);
      this.spin *= 0.94;
      this.roll *= 0.94;
      busy = true;
    } else if (!this.active && !still.matches) {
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
    const { x: cx, y: cy, r } = this.fit(width, height);
    Object.assign(this, { cx, cy, r });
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
    const air = ctx.createRadialGradient(cx + dx * r * 0.06, cy + dy * r * 0.06, r * 0.94, cx + dx * r * 0.05, cy + dy * r * 0.05, r * 1.22);
    air.addColorStop(0, dark ? "rgba(188,120,255,.5)" : "rgba(140,80,220,.42)");
    air.addColorStop(0.3, dark ? "rgba(160,90,240,.17)" : "rgba(150,90,230,.14)");
    air.addColorStop(1, "rgba(150,90,240,0)");
    ctx.fillStyle = air;
    ctx.beginPath(); ctx.arc(cx, cy, r * 1.22, 0, 7); ctx.fill();

    ctx.fillStyle = "#33184f";
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, 7); ctx.fill();

    const borders = new Path2D();
    for (const country of this.countries) {
      const path = new Path2D();
      let any = false;
      for (const points of country.rings) any = this.trace(path, borders, points, sl, cl, sp, cp) || any;
      if (!any) continue;
      const score = this.tint.get(country.name);
      const chosen = this.active?.name === country.name;
      ctx.fillStyle = "#6c4a8f";
      ctx.fill(path);
      if (chosen || score !== undefined) {
        ctx.globalAlpha = chosen ? 1 : 0.2 + 0.4 * Math.min(1, Math.max(0, (score - 20) / 55));
        ctx.fillStyle = heat(chosen ? this.active.score : score, true);
        ctx.fill(path);
        ctx.globalAlpha = 1;
      }
    }
    ctx.strokeStyle = "rgba(43,20,68,.75)";
    ctx.lineWidth = Math.max(0.6, r / 520);
    ctx.stroke(borders);

    // Night, and a little shine where the sun stands
    const shade = ctx.createLinearGradient(cx - dx * r, cy - dy * r, cx + dx * r, cy + dy * r);
    for (let i = 0; i <= 12; i += 1) {
      const t = i / 6 - 1;
      const lit = t * flat + Math.sqrt(Math.max(0, 1 - t * t)) * light[2];
      const night = Math.min(1, Math.max(0, 0.5 - lit * 2.2));
      shade.addColorStop(i / 12, `rgba(16,5,28,${(night * 0.62).toFixed(3)})`);
    }
    ctx.fillStyle = shade;
    ctx.beginPath(); ctx.arc(cx, cy, r + 0.5, 0, 7); ctx.fill();
    const edge = ctx.createRadialGradient(cx, cy, r * 0.72, cx, cy, r);
    edge.addColorStop(0, "rgba(190,130,255,0)");
    edge.addColorStop(0.85, "rgba(190,130,255,.10)");
    edge.addColorStop(1, "rgba(226,190,255,.42)");
    ctx.fillStyle = edge;
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, 7); ctx.fill();

    this.drawBeams(ctx, see, now);
  }

  trace(path, borders, points, sl, cl, sp, cp) {
    const { cx, cy, r } = this;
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
    const { cx, cy, r } = this;
    const grow = 1 - (1 - this.grow) ** 3;
    const beams = this.beams.map((beam) => ({ ...beam, seen: see(beam.at) })).sort((a, b) => a.seen[2] - b.seen[2]);
    for (const { id, score, seen: [x, y, z] } of beams) {
      const chosen = this.active?.id === id;
      const dim = this.active?.id && !chosen ? 0.45 : 1;
      const high = (0.05 + 0.4 * Math.max(0, (score - 40) / 40) ** 1.3) * grow;
      const [tx, ty] = [x * (1 + high), y * (1 + high)];
      if (z < 0 && Math.hypot(tx, ty) < 1) continue; // behind the planet
      const [ax, ay, bx, by] = [cx + x * r, cy - y * r, cx + tx * r, cy - ty * r];
      const colour = heat(score, true);
      const wide = Math.max(2, r / (chosen ? 75 : 115));
      const line = ctx.createLinearGradient(ax, ay, bx + 0.01, by);
      line.addColorStop(0, `${colour}33`);
      line.addColorStop(1, colour);
      ctx.globalAlpha = z < 0 ? 0.3 * dim : dim;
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
    const [x, y, z] = see(beam?.at ?? this.active.country.centre);
    if (z <= 0) return;
    const age = (now - this.pulse) / 1400;
    ctx.strokeStyle = "#fff6e6";
    ctx.lineWidth = Math.max(1.2, r / 260);
    for (const t of still.matches ? [0.35] : age < 3 ? [age % 1] : [0.35]) {
      ctx.globalAlpha = still.matches || age >= 3 ? 0.55 : 1 - t;
      const size = r * (0.03 + 0.13 * t);
      const angle = Math.atan2(-y, x);
      ctx.beginPath(); ctx.ellipse(cx + x * r, cy - y * r, size * Math.max(0.15, z), size, angle, 0, 7); ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  countryAt(px, py) {
    const box = this.canvas.getBoundingClientRect();
    const [x, y] = [(px - box.left - this.cx) / this.r, -(py - box.top - this.cy) / this.r];
    const flat = x * x + y * y;
    if (flat > 1) return null;
    const z = Math.sqrt(1 - flat);
    const [sp, cp] = [Math.sin(this.lat * RAD), Math.cos(this.lat * RAD)];
    const up = y * cp + z * sp;
    const lat = Math.asin(up) / RAD;
    const lon = shortest(this.lon + Math.atan2(x, z * cp - y * sp) / RAD);
    const near = (c) => Math.hypot(shortest(c.at[0] - lon) * Math.cos(lat * RAD), c.at[1] - lat);
    // Small countries would be impossible to hit, so they win when the tap is close to their middle.
    const small = this.countries.filter((c) => c.name && !c.flat.length && near(c) < 2).sort((a, b) => near(a) - near(b))[0];
    return (small ?? this.countries.findLast((c) => c.flat.some((flat) => [0, 3600, -3600].some((turn) => inside(lon * 10 + turn, lat * 10, flat)))))?.name || null;
  }

  /** A finger on the planet turns it, in every direction. A finger beside it scrolls the page. */
  listen() {
    const { canvas } = this;
    let from = null;
    let grabbed = false;
    canvas.addEventListener("touchstart", ({ touches: [one, two] }) => {
      const box = canvas.getBoundingClientRect();
      grabbed = !two && Math.hypot(one.clientX - box.left - this.cx, one.clientY - box.top - this.cy) < this.r;
    }, { passive: true });
    canvas.addEventListener("touchmove", (event) => { if (grabbed && event.cancelable) event.preventDefault(); }, { passive: false });
    canvas.addEventListener("pointerdown", (event) => {
      if (event.button || !event.isPrimary) return;
      from = { x: event.clientX, y: event.clientY, lon: this.lon, lat: this.lat, last: event, top: scrollY, moved: false };
      this.spin = this.roll = 0;
    });
    canvas.addEventListener("pointermove", (event) => {
      if (!from) {
        if (event.pointerType === "mouse") canvas.style.cursor = this.countryAt(event.clientX, event.clientY) ? "pointer" : "";
        return;
      }
      if (!event.isPrimary) return;
      const [x, y] = [event.clientX - from.x, event.clientY - from.y];
      if (!from.moved && Math.hypot(x, y) < 6) return;
      if (!from.moved) { from.moved = true; this.turn = null; this.held = true; canvas.setPointerCapture(event.pointerId); canvas.style.cursor = "grabbing"; }
      const degrees = 1 / (this.r * RAD);
      this.lon = from.lon - x * degrees;
      const wanted = from.lat + y * degrees;
      this.lat = between(wanted);
      // At its top or bottom the planet stops, and the rest of the swipe moves the page.
      if (grabbed) scrollTo({ top: from.top - (wanted - this.lat) / degrees, behavior: "instant" });
      this.spin = (event.clientX - from.last.clientX) * degrees;
      this.roll = (event.clientY - from.last.clientY) * degrees;
      from.last = event;
      this.wake();
    });
    const end = (event) => {
      if (!from) return;
      const { moved, last } = from;
      from = null;
      this.held = false;
      canvas.style.cursor = "";
      if (!moved && event.type === "pointerup") { const name = this.countryAt(event.clientX, event.clientY); if (name) this.onpick(name); }
      if (still.matches || event.timeStamp - last.timeStamp > 90) this.spin = this.roll = 0; // held still before letting go
      this.wake();
    };
    canvas.addEventListener("pointerup", end);
    canvas.addEventListener("pointercancel", end);
  }
}
