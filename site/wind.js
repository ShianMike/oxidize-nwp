// Animate the archived wind vectors on a relief plot. Heights and brightness
// are relative to the selected layer. The numeric readout uses the source cell.
async function windPlot() {
  const canvas = document.querySelector(".plot canvas");
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const response = await fetch("wind.json");
  if (!response.ok) return;
  const data = await response.json();
  const nx = data.width - 1;
  const ny = data.height - 1;
  const toggle = document.getElementById("motion");
  const levels = document.querySelector(".levels");
  const position = document.getElementById("position");
  const speed = document.getElementById("speed");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const background = document.createElement("canvas");
  const surface = background.getContext("2d");
  const cells = [];
  const particles = [];
  const initial = (data.north - 39) / data.step * data.width + (-97 - data.west) / data.step;
  let grid, max, width, height, selection, frame, lastTime = 0;
  let playing = !reduced.matches, visible = false;
  const clamp = v => Math.min(1, Math.max(0, v));

  // Bilinear interpolation on the regular 1° grid. The first row is north.
  function sample(x, y) {
    const a = clamp(x) * nx;
    const b = clamp(y) * ny;
    const i = Math.min(nx - 1, Math.floor(a));
    const j = Math.min(ny - 1, Math.floor(b));
    const k = j * data.width + i;
    const fx = a - i, fy = b - j;
    const at = arr => data.scale * (
      (arr[k] * (1 - fx) + arr[k + 1] * fx) * (1 - fy) +
      (arr[k + data.width] * (1 - fx) + arr[k + data.width + 1] * fx) * fy
    );
    const u = at(grid.u), v = at(grid.v);
    return {u, v, magnitude: Math.sqrt(u * u + v * v)};
  }

  // An oblique projection keeps the entire jet visible on narrow screens.
  function project(x, y, fraction) {
    return [
      width * (.5 + (x - .5) * (1.06 + .18 * y) + .13 * (y - .5)),
      height * (.65 + (y - .5) * .99 - .29 * (x - .5)
        + .10 * Math.sin(6.28 * x - .45) - .32 * fraction ** 1.6)
    ];
  }

  function buildLayer() {
    surface.fillStyle = "#090c0b";
    surface.fillRect(0, 0, width, height);
    cells.length = 0;
    for (let row = 0; row <= ny; row++) {
      for (let col = 0; col <= nx; col++) {
        const value = sample(col / nx, row / ny).magnitude;
        const [x, y] = project(col / nx, row / ny, value / max);
        cells.push({index: cells.length, x, y, value, lat: data.north - row * data.step, lon: data.west + col * data.step});
      }
    }
    for (let x = 10; x < width; x += 20) {
      for (let y = 10; y < height; y += 20) {
        surface.fillStyle = "#39443e";
        surface.fillRect(x, y, 1, 1);
      }
    }
    const columns = Math.max(92, Math.round(width / 4.1));
    const rows = Math.max(58, Math.round(height / 4.1));
    for (let j = 0; j <= rows; j++) {
      const y = j / rows;
      for (let i = 0; i <= columns; i++) {
        const x = i / columns;
        const f = sample(x, y).magnitude / max;
        const [px, py] = project(x, y, f);
        const fade = clamp(8 * Math.min(y, 1 - y, py / height, 1 - py / height));
        surface.globalAlpha = (.17 + .83 * f * f) * fade;
        surface.fillStyle = f > .89 ? "#e8fff2" : f > .51 ? "#99f9b8" : "#60b486";
        surface.beginPath();
        surface.arc(px, py, .53 + 1.18 * f ** 1.6, 0, Math.PI * 2);
        surface.fill();
      }
    }
    surface.globalAlpha = 1;
    particles.length = 0;
    for (let i = 0; i < Math.min(width * 1.95, 1360); i++) {
      particles.push({x: Math.random(), y: Math.random(), age: Math.random(), trail: []});
    }
    for (let i = 0; i < 15; i++) advance(1 / 30);
    choose(cells[selection?.index ?? initial]);
  }

  function choose(cell) {
    if (cell === selection) return;
    selection = cell;
    position.textContent = cell.lat + "°N  " + Math.abs(cell.lon) + "°W";
    speed.textContent = cell.value.toFixed(1) + " m/s";
    canvas.setAttribute("aria-label", "GFS wind speed at " + position.textContent + ", " + speed.textContent
      + ". Use arrow keys to move between grid cells.");
    if (!frame) draw();
  }

  function advance(dt) {
    // Convert eastward and northward wind into grid displacements. Speed up
    // elapsed time for display and account for longitude scale at each latitude.
    const degrees = dt * 12800 / 111195;
    for (const point of particles) {
      if (point.age >= 1 || point.x < 0 || point.x > 1 || point.y < 0 || point.y > 1) {
        point.x = Math.random();
        point.y = Math.random();
        point.age = 0;
        point.trail.length = 0;
      }
      const {u, v, magnitude} = sample(point.x, point.y);
      const latitude = (data.north - point.y * ny * data.step) * Math.PI / 180;
      point.f = magnitude / max;
      point.trail.push(project(point.x, point.y, point.f));
      if (point.trail.length > 15) point.trail.shift();
      point.x += degrees * u / (nx * data.step * Math.cos(latitude));
      point.y -= degrees * v / (ny * data.step);
      point.age += dt / 4;
    }
  }

  function draw() {
    ctx.drawImage(background, 0, 0, width, height);
    ctx.lineWidth = .8;
    for (const {trail, f, age} of particles) {
      const opacity = clamp(Math.min(age, 1 - age) * 6) * (.13 + .72 * f);
      ctx.strokeStyle = f > .75 ? "#daffeb" : "#76ffb4";
      ctx.globalAlpha = opacity * .8;
      ctx.beginPath();
      for (const [x, y] of trail) ctx.lineTo(x, y);
      ctx.stroke();
      const [x, y] = trail[trail.length - 1];
      ctx.globalAlpha = opacity;
      ctx.fillStyle = "#ecfff3";
      ctx.fillRect(x - 1, y - 1, 2, 2);
    }
    ctx.globalAlpha = 1;
    const {x, y} = selection;
    ctx.strokeStyle = "#e8fff38a";
    ctx.lineWidth = 1;
    ctx.setLineDash([1, 5]);
    ctx.beginPath();
    ctx.moveTo(x, y + 9);
    ctx.lineTo(x, height);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.strokeStyle = "#070908";
    ctx.lineWidth = 3;
    ctx.strokeRect(x - 6, y - 6, 12, 12);
    ctx.strokeStyle = "#fff";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(x - 6, y - 6, 12, 12);
    ctx.fillStyle = "#fff";
    ctx.fillRect(x - 2, y - 2, 4, 4);
  }

  function tick(now) {
    if (now - lastTime >= 32) {
      advance(Math.min(.06, (now - lastTime) / 1000));
      draw();
      lastTime = now;
    }
    frame = requestAnimationFrame(tick);
  }

  function updateMotion() {
    cancelAnimationFrame(frame);
    frame = null;
    toggle.classList.toggle("paused", !playing);
    toggle.title = playing ? "Pause animation" : "Play animation";
    toggle.setAttribute("aria-label", toggle.title);
    if (!document.hidden && visible && playing) {
      lastTime = performance.now();
      frame = requestAnimationFrame(tick);
    }
  }

  function changeLevel(level) {
    grid = data.layers[level];
    max = Math.max(...grid.u.map((u, i) => Math.hypot(u, grid.v[i]))) * data.scale;
    for (const button of levels.children) button.setAttribute("aria-pressed", button.dataset.level === level);
    buildLayer();
    draw();
  }

  function resize() {
    width = canvas.clientWidth;
    height = canvas.clientHeight;
    const ratio = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = background.width = Math.round(width * ratio);
    canvas.height = background.height = Math.round(height * ratio);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    surface.setTransform(ratio, 0, 0, ratio, 0, 0);
    if (grid) {
      buildLayer();
      draw();
    }
  }

  resize();
  changeLevel("250");
  canvas.tabIndex = 0;
  canvas.addEventListener("keydown", event => {
    const index = selection.index;
    const row = Math.floor(index / data.width);
    const col = index % data.width;
    const steps = {
      ArrowLeft: col > 0 ? -1 : 0, ArrowRight: col < nx ? 1 : 0,
      ArrowUp: row > 0 ? -data.width : 0, ArrowDown: row < ny ? data.width : 0,
      Home: initial - index
    };
    if (Object.hasOwn(steps, event.key)) {
      event.preventDefault();
      choose(cells[index + steps[event.key]]);
    }
  });
  canvas.addEventListener("pointermove", inspect);
  canvas.addEventListener("pointerdown", inspect);
  function inspect(event) {
    const {offsetX, offsetY} = event;
    const d = cell => (cell.x - offsetX) ** 2 + (cell.y - offsetY) ** 2;
    choose(cells.reduce((a, b) => d(a) < d(b) ? a : b));
  }
  for (const button of levels.children) {
    button.addEventListener("click", () => changeLevel(button.dataset.level));
  }
  toggle.addEventListener("click", () => { playing = !playing; updateMotion(); });
  reduced.addEventListener("change", () => { playing = !reduced.matches; updateMotion(); });
  document.addEventListener("visibilitychange", updateMotion);
  new ResizeObserver(resize).observe(canvas);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    updateMotion();
  }).observe(canvas);
  document.getElementById("fallback").hidden = true;
  toggle.hidden = levels.hidden = false;
}

windPlot().catch(() => {
  document.getElementById("fallback").hidden = false;
});
