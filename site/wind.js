// A single archived GFS analysis. Longitudes start at Greenwich and wrap east.
const radians = Math.PI / 180;
const turn = 2 * Math.PI;
const radius = 250;
const sinView = Math.sin(13 * radians);
const cosView = Math.cos(13 * radians);

function point(lon, lat) {
  const r = Math.cos(lat);
  return { x: r * Math.sin(lon), y: Math.sin(lat), z: r * Math.cos(lon) };
}

function surface(land) {
  const dots = [];
  // Keep the separation between dots nearly constant towards the poles.
  const rows = 144;
  for (let i = 0; i < rows; i++) {
    const lat = 90 - (i + 0.5) * 180 / rows;
    const count = Math.round(2 * rows * Math.cos(lat * radians));
    const row = land[Math.round((90 - lat) * 2)];
    for (let j = 0; j < count; j++) {
      const lon = (j + (i % 2) / 2) * 360 / count;
      const col = Math.round(lon * 2) % 720;
      const solid = row.charCodeAt(col >> 3) & (1 << (col % 8));
      const dot = point(lon * radians, lat * radians);
      dot.land = Boolean(solid);
      dots.push(dot);
    }
  }
  return dots;
}

// Interpolate wind on the 2 degree grid, including across the longitude seam.
function sample(rows, lon, lat) {
  const x = ((lon / radians / 2) % 180 + 180) % 180;
  const y = (90 - lat / radians) / 2;
  const i = Math.floor(x), j = Math.floor(y);
  const next = (i + 1) % 180;
  const mix = row => row.charCodeAt(i) * (1 - (x - i)) + row.charCodeAt(next) * (x - i);
  return mix(rows[j]) * (1 - (y - j)) + mix(rows[j + 1]) * (y - j) - 128;
}

function winds(u, v) {
  // Precompute short paths on the sphere. Stagger their starts and fade the
  // ends so the field is already flowing the first time it comes into view.
  const paths = [];
  let seed = 425;
  function random() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  }
  for (let i = 0; i < 2100; i++) {
    let lon = random() * turn, lat = Math.asin(random() * 2 - 1);
    const path = [];
    const length = 40 + Math.floor(random() * 30);
    for (let j = 0; j < length && Math.abs(lat) < 85 * radians; j++) {
      const east = sample(u, lon, lat), north = sample(v, lon, lat);
      const p = point(lon, lat);
      p.strength = Math.min(1, Math.hypot(east, north) / 55);
      path.push(p);
      lon += east * 0.00024 / Math.cos(lat);
      lat += north * 0.00024;
    }
    if (path.length > 12) paths.push({ path, offset: random() * path.length });
  }
  return paths;
}

// Cache the lighting and reuse the same pixel buffer. Blending the soft dots
// together here avoids a separate canvas path and fill for each wind particle.
function renderer(ctx, size) {
  const scale = size / 576;
  const center = size / 2;
  const tilt = -12 * radians;
  const cosTilt = Math.cos(tilt) * radius * scale;
  const sinTilt = Math.sin(tilt) * radius * scale;
  const palette = [0x124138, 0x1c5241, 0x28634d, 0x347359, 0x4a9472,
    0x5aaf81, 0x72d99e, 0x95f7b8, 0xb1ffca, 0xd5ffdf, 0xeffff3];
  ctx.canvas.width = ctx.canvas.height = size;
  ctx.save();
  ctx.translate(center, center);
  ctx.scale(scale, scale);
  ctx.rotate(tilt);
  const glow = ctx.createRadialGradient(0, 0, 240, 0, 0, 288);
  glow.addColorStop(0, "rgba(92, 255, 175, .14)");
  glow.addColorStop(0.36, "rgba(77, 240, 154, .04)");
  glow.addColorStop(1, "rgba(55, 200, 136, 0)");
  ctx.fillStyle = glow;
  ctx.fillRect(-288, -288, 576, 576);
  const light = ctx.createRadialGradient(-90, -132, 6, 0, 0, radius);
  light.addColorStop(0, "#133429");
  light.addColorStop(.48, "#0a211a");
  light.addColorStop(.86, "#061010");
  light.addColorStop(1, "#0b241d");
  ctx.fillStyle = light;
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, turn);
  ctx.fill();
  ctx.restore();
  const base = ctx.getImageData(0, 0, size, size).data;
  const frame = ctx.createImageData(size, size);
  const pixels = frame.data;

  // The canvas includes a 38-unit margin around the sphere. Keep the edge
  // of each dot soft even when its projected radius is less than one pixel.
  function dot(x, y, r, color, opacity) {
    const cx = center + x * cosTilt - y * sinTilt - .5;
    const cy = center + y * cosTilt + x * sinTilt - .5;
    const edge = r * scale + .5;
    const red = color >> 16, green = (color >> 8) & 255, blue = color & 255;
    for (let row = Math.ceil(cy - edge); row <= cy + edge; row++) {
      const dy = row - cy;
      for (let col = Math.ceil(cx - edge); col <= cx + edge; col++) {
        const dx = col - cx;
        const d2 = dx * dx + dy * dy;
        if (d2 >= edge * edge) continue;
        const a = opacity * Math.min(1, edge - Math.sqrt(d2));
        const i = (row * size + col) * 4;
        pixels[i] += a * (red - pixels[i]);
        pixels[i + 1] += a * (green - pixels[i + 1]);
        pixels[i + 2] += a * (blue - pixels[i + 2]);
      }
    }
  }

  return function paint(dots, paths, seconds) {
    pixels.set(base);
    // Orthographic projection. The globe turns east once every 80 seconds.
    const angle = (28 - seconds * 4.5) * radians;
    const sin = Math.sin(angle), cos = Math.cos(angle);
    for (const p of dots) {
      const front = p.z * cos + p.x * sin;
      const z = front * cosView + p.y * sinView;
      if (z <= 0) continue;
      const x = p.x * cos - p.z * sin;
      const y = front * sinView - p.y * cosView;
      const sun = Math.max(0, z * .56 - x * .5 - y * .66);
      const tone = p.land ? 3 + Math.round(7 * sun) : Math.round(3 * sun);
      const dotRadius = (p.land ? 1.76 + .55 * sun : .62 + .22 * sun) * Math.min(1, .44 + z);
      dot(x, y, dotRadius, palette[tone], 1);
    }

    for (const { path, offset } of paths) {
      const t = (seconds * 13 + offset) % path.length;
      const fade = Math.min(1, t / 8, (path.length - t - 1) / 8);
      if (fade <= 0) continue;
      const head = Math.floor(t);
      const fraction = t - head;
      for (let j = 0; j < 12 && j <= head; j++) {
        const a = path[head - j], b = path[head - j + 1];
        const px = a.x + (b.x - a.x) * fraction;
        const py = a.y + (b.y - a.y) * fraction;
        const pz = a.z + (b.z - a.z) * fraction;
        const front = pz * cos + px * sin;
        const z = front * cosView + py * sinView;
        if (z <= 0) continue;
        const x = px * cos - pz * sin;
        const y = front * sinView - py * cosView;
        const tail = 1 - j / 12;
        const opacity = Math.min(1, 4 * z) * fade * tail * (.33 + .67 * a.strength);
        dot(x, y, .32 + tail * (.54 + .55 * a.strength), 0x9affcd, opacity);
      }
    }
    ctx.putImageData(frame, 0, 0);
  };
}

// The background is decorative. Each strip has its own pulse while a slower
// wave crosses the full width. Reuse the tile instead of drawing every dot.
function backdrop(canvas, tile) {
  const ctx = canvas.getContext("2d");
  const width = canvas.width = canvas.clientWidth;
  const height = canvas.height = canvas.clientHeight;
  const step = width < 820 ? 18 : 24;
  const amplitude = width < 820 ? .62 : 1;
  ctx.fillStyle = ctx.createPattern(tile, "repeat");
  return seconds => {
    ctx.clearRect(0, 0, width, height);
    for (let x = 0; x < width; x += step) {
      const i = x / step;
      const wave = Math.sin(i * .24 - seconds * .66);
      const pulse = Math.sin(i * 2.34 + seconds * 1.25);
      const drift = (seconds * (6 + 1.8 * Math.cos(i * 3.6))) % tile.height;
      const crest = .35 + .17 * wave + .09 * pulse + .1 * Math.cos(.56 * i - seconds);
      const h = height * amplitude * crest;
      ctx.save();
      ctx.translate(0, -drift);
      ctx.globalAlpha = .12;
      ctx.fillRect(x, drift, step, height);
      ctx.globalAlpha = .16 + .05 * pulse;
      ctx.fillRect(x, height + drift - h - height * .16, step - 6, h + height * .16);
      ctx.globalAlpha = .31 + .08 * wave;
      ctx.fillRect(x, height + drift - h, step - 6, h);
      ctx.restore();
    }
  };
}

async function animateGlobe(canvas) {
  const pattern = document.querySelector(".dither");
  const tile = new Image();
  tile.src = "bars.svg";
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas unavailable");
  const response = await fetch("wind.json");
  if (!response.ok) throw new Error("GFS data unavailable");
  const data = await response.json();
  const decode = rows => rows.map(row => atob(row));
  const dots = surface(decode(data.land));
  const paths = winds(decode(data.u), decode(data.v));
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let paint, drawBars, lastBars = -1;
  let visible = false, frame = 0, previous = 0, elapsed = 0;

  function draw() {
    // The dots move under eight CSS pixels per second. Half the globe's
    // refresh rate still moves them by about half a pixel per step.
    if (drawBars && elapsed - lastBars >= 1 / 15 - .002) {
      drawBars(elapsed);
      lastBars = elapsed;
    }
    paint(dots, paths, elapsed);
  }

  function tick(now) {
    if (now - previous >= 1000 / 30 - 1) {
      if (previous) elapsed += Math.min(now - previous, 100) / 1000;
      previous = now;
      draw();
    }
    frame = requestAnimationFrame(tick);
  }

  function sync() {
    cancelAnimationFrame(frame);
    if (!visible || !paint || document.hidden) return;
    previous = 0;
    draw();
    if (!reduced.matches) frame = requestAnimationFrame(tick);
  }

  function resize() {
    if (tile.naturalWidth) {
      drawBars = backdrop(pattern, tile);
      lastBars = -1;
    }
    const width = Math.min(960, Math.round(canvas.clientWidth * Math.min(2, devicePixelRatio)));
    if (width && (!paint || width !== canvas.width)) {
      paint = renderer(ctx, width);
    }
    sync();
  }
  const observer = new ResizeObserver(resize);
  observer.observe(pattern);
  observer.observe(canvas);
  if (!tile.complete) tile.addEventListener("load", resize);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    sync();
  }).observe(pattern);
  reduced.addEventListener("change", sync);
  document.addEventListener("visibilitychange", sync);
}

const globe = document.querySelector(".globe");
animateGlobe(globe).catch(() => { globe.hidden = true; });
