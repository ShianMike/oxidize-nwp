// Smooth discrete wheel notches only. Continuous pixel deltas, zoom, touch
// and scrolling inside the provider list keep the browser's own behavior.
function smoothWheel() {
  const motion = matchMedia("(prefers-reduced-motion: no-preference)");
  let frame = 0, target = 0, lastY = 0;
  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
  }

  window.addEventListener("wheel", event => {
    const { deltaMode, deltaY } = event;
    const lines = deltaMode === WheelEvent.DOM_DELTA_LINE;
    const notch = deltaMode === WheelEvent.DOM_DELTA_PIXEL &&
      (deltaY % 100 === 0 || deltaY % 120 === 0);
    if (!motion.matches || !event.cancelable || event.defaultPrevented ||
        !deltaY || (!lines && !notch) || event.deltaX || event.ctrlKey ||
        event.metaKey || event.altKey || event.shiftKey ||
        event.target.closest?.(".choices, input, select, textarea, [contenteditable]")) {
      stop();
      return;
    }

    const delta = lines ? deltaY * 24 : deltaY;
    const start = window.scrollY;
    const max = document.documentElement.scrollHeight - innerHeight;
    const sameDirection = frame && Math.abs(lastY - start) < 1 && (target - start) * delta > 0;
    target = Math.max(0, Math.min(max, (sameDirection ? target : start) + delta));
    stop();
    if (target === start) return;
    event.preventDefault();
    lastY = start;
    const began = performance.now();
    function step(now) {
      frame = 0;
      if (!motion.matches || Math.abs(window.scrollY - lastY) > 1) return;
      const t = Math.max(0, Math.min(1, (now - began) / 215));
      const top = target + (start - target) * (1 - t) ** 3;
      window.scrollTo({ top, behavior: "instant" });
      lastY = window.scrollY;
      if (t < 1) frame = requestAnimationFrame(step);
    }
    frame = requestAnimationFrame(step);
  }, { passive: false });
  for (const event of ["pointerdown", "keydown", "hashchange", "pagehide"]) {
    window.addEventListener(event, stop);
  }
}

smoothWheel();

// The backing select owns the value used in catalog links and filtering.
function catalogPicker(select, normalize) {
  const root = select.parentElement;
  const editable = select.id === "provider";
  const label = select.getAttribute("aria-label");
  const field = document.createElement(editable ? "input" : "button");
  const list = document.createElement("div");
  field.className = "picker";
  field.setAttribute("role", "combobox");
  field.setAttribute("aria-label", label);
  field.setAttribute("aria-expanded", "false");
  list.id = select.id + "-choices";
  field.setAttribute("aria-controls", list.id);
  if (editable) {
    field.autocomplete = "off";
    field.spellcheck = false;
    field.placeholder = "Find a provider";
    field.setAttribute("aria-autocomplete", "list");
  } else {
    field.type = "button";
  }
  list.className = "choices";
  list.hidden = true;
  list.setAttribute("role", "listbox");
  list.setAttribute("aria-label", label);
  const options = Array.from(select.options, (option, i) => {
    const item = document.createElement("div");
    item.id = list.id + "-" + i;
    item.textContent = option.text;
    item.setAttribute("role", "option");
    list.append(item);
    return item;
  });
  const empty = document.createElement("div");
  empty.className = "no-choice";
  empty.textContent = "No matching providers";
  empty.setAttribute("role", "status");
  empty.hidden = true;
  if (editable) list.append(empty);
  select.hidden = true;
  root.append(field, list);
  let active;

  function sync() {
    const text = select.selectedOptions[0].text;
    if (editable) field.value = text;
    else field.textContent = text;
    field.title = text;
    options.forEach((item, i) => item.setAttribute("aria-selected", select.selectedIndex === i));
  }

  function highlight(item) {
    active?.classList.remove("active");
    active = item;
    if (active) {
      active.classList.add("active");
      field.setAttribute("aria-activedescendant", active.id);
      active.scrollIntoView({ block: "nearest", behavior: "instant" });
    } else {
      field.removeAttribute("aria-activedescendant");
    }
  }

  function open() {
    if (!list.hidden) return;
    if (editable) field.value = "";
    options.forEach(item => { item.hidden = false; });
    empty.hidden = true;
    const box = root.getBoundingClientRect();
    const below = innerHeight - box.bottom;
    const above = below < Math.min(280, options.length * 44 + 28) && box.top > below;
    list.classList.toggle("above", above);
    list.style.maxHeight = Math.min(318, Math.max(116, (above ? box.top : below) - 18)) + "px";
    list.hidden = false;
    field.setAttribute("aria-expanded", "true");
    highlight(options[select.selectedIndex]);
  }

  function close() {
    if (list.hidden) return;
    highlight(null);
    list.hidden = true;
    field.setAttribute("aria-expanded", "false");
    sync();
  }

  function choose(item) {
    if (!item) return;
    select.selectedIndex = options.indexOf(item);
    close();
    select.dispatchEvent(new Event("input", { bubbles: true }));
  }

  field.addEventListener("click", () => {
    field.focus({ preventScroll: true });
    if (list.hidden) open();
    else if (!editable) close();
  });
  field.addEventListener("blur", close);
  // Keep the keyboard focus on the combobox while selecting an option.
  list.addEventListener("mousedown", event => event.preventDefault());
  list.addEventListener("click", event => choose(event.target.closest('[role="option"]')));

  if (editable) {
    field.addEventListener("focus", () => field.select());
    field.addEventListener("beforeinput", open);
    field.addEventListener("input", () => {
      const term = normalize(field.value.trim());
      for (const item of options) {
        item.hidden = term !== "" && (item === options[0] || !normalize(item.textContent).includes(term));
      }
      highlight(options.find(item => !item.hidden));
      empty.hidden = Boolean(active);
    });
  }

  field.addEventListener("keydown", event => {
    const key = event.key;
    if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
    if (key === "Escape" || key === "Tab") {
      if (key === "Escape" && !list.hidden) event.preventDefault();
      close();
      return;
    }
    const keys = ["ArrowDown", "ArrowUp", "Home", "End", "Enter"];
    if (!editable) keys.push(" ");
    if (!keys.includes(key)) return;
    if (editable && (key === "Home" || key === "End") && !list.hidden && field.value) return;
    event.preventDefault();
    if (list.hidden) {
      open();
      if (key !== "Home" && key !== "End") return;
    }
    if (key === "Enter" || key === " ") return choose(active);
    const visible = options.filter(item => !item.hidden);
    const index = visible.indexOf(active);
    const next = key === "Home" ? 0 : key === "End" ? visible.length - 1
      : index + (key === "ArrowDown" ? 1 : -1);
    highlight(visible[Math.max(0, Math.min(next, visible.length - 1))]);
  });
  select.addEventListener("input", sync);
  sync();
  return sync;
}

const search = document.querySelector("search");

if (search) {
  const query = document.getElementById("query");
  const provider = document.getElementById("provider");
  const scope = document.getElementById("scope");
  const sort = document.getElementById("sort");
  const clear = document.getElementById("clear");
  const results = document.getElementById("results");
  const table = document.querySelector("table");
  const body = table.tBodies[0];
  const empty = document.querySelector(".empty");
  const controls = { q: query, provider, scope, sort };
  const normalize = value => value.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
  const rows = [...body.rows].map(row => {
    const id = row.cells[0].textContent;
    const agency = row.dataset.provider;
    return {
      row, id, provider: agency, type: row.dataset.type,
      products: Number(row.querySelector(".count").textContent),
      terms: normalize([id, row.cells[1].textContent, agency, row.dataset.terms].join(" "))
    };
  });

  function update() {
    const phrase = normalize(query.value.trim());
    const terms = phrase.split(/\s+/);
    const order = sort.value;
    const sorted = [...rows];
    if (order === "products") sorted.sort((a, b) => b.products - a.products);
    if (order === "provider" || order === "id") {
      sorted.sort((a, b) => a[order].localeCompare(b[order], "en"));
    }
    if (phrase && !order) {
      const score = x => x.id === phrase ? 2 : Number(x.id.startsWith(phrase));
      sorted.sort((a, b) => score(b) - score(a));
    }
    let count = 0;
    const filter = new URLSearchParams();
    for (const [key, input] of Object.entries(controls)) {
      if (input.value) filter.set(key, input.value);
    }
    const suffix = filter.size ? "?" + filter : "";
    if (location.search !== suffix) history.replaceState(null, "", location.pathname + suffix);
    sorted.forEach(({row, terms: haystack, provider: agency, type}, index) => {
      const match = (!provider.value || agency === provider.value)
        && (!scope.value || type === scope.value) && terms.every(term => haystack.includes(term));
      row.hidden = !match;
      if (match) count++;
      if (row !== body.rows[index]) body.insertBefore(row, body.rows[index]);
    });
    results.textContent = count === 1 ? "1 grid" : count + " grids";
    clear.hidden = !filter.size;
    table.hidden = count === 0;
    empty.hidden = count > 0;
  }

  const params = new URLSearchParams(location.search);
  for (const [key, input] of Object.entries(controls)) {
    const saved = params.get(key);
    if (saved) input.value = saved;
    if (input.selectedIndex === -1) input.selectedIndex = 0;
    input.addEventListener("input", update);
  }
  const syncPickers = [provider, scope, sort].map(select => catalogPicker(select, normalize));
  clear.addEventListener("click", () => {
    for (const input of Object.values(controls)) input.value = "";
    syncPickers.forEach(sync => sync());
    update();
    query.focus();
  });
  document.addEventListener("keydown", event => {
    if (event.key === "/" && !event.ctrlKey && !event.metaKey && !event.altKey
        && !event.target.matches("input,select,textarea")) {
      event.preventDefault();
      query.focus();
    }
  });
  search.hidden = false;
  update();
}

const urlCommand = document.getElementById("urls");
if (urlCommand) {
  const products = document.querySelectorAll("[data-command]");
  const hint = document.querySelector(".hint");
  hint.hidden = false;
  for (const product of products) {
    product.disabled = false;
    product.addEventListener("click", () => {
      for (const item of products) item.setAttribute("aria-pressed", item === product);
      urlCommand.textContent = product.dataset.command;
      document.querySelector('[data-target="urls"]').textContent = "Copy";
    });
  }
}

const install = document.getElementById("install-command");
if (install) {
  const methods = document.querySelector(".methods");
  const buttons = methods.querySelectorAll("[data-method]");
  const copy = document.querySelector(".install-copy");
  function selectMethod(button) {
    for (const item of buttons) item.setAttribute("aria-pressed", item === button);
    install.textContent = button.dataset.install;
    copy.textContent = "Copy";
  }
  for (const button of buttons) button.addEventListener("click", () => selectMethod(button));
  selectMethod(buttons[0]);
  methods.hidden = false;
}

for (const button of document.querySelectorAll(".copy")) {
  if (!navigator.clipboard) continue;
  button.hidden = false;
  button.setAttribute("aria-live", "polite");
  let reset;
  const original = button.textContent;
  button.addEventListener("click", async () => {
    const code = document.getElementById(button.dataset.target);
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
    } catch {
      code.scrollIntoView({ block: "center" });
      window.getSelection().selectAllChildren(code);
      button.textContent = "Selected";
    }
    clearTimeout(reset);
    reset = setTimeout(() => { button.textContent = original; }, 1800);
  });
}

const archiveLink = document.getElementById("archive");
if (archiveLink) {
  const buttons = document.querySelectorAll("[data-platform]");
  const platforms = {
    windows: ["windows-x86_64.zip", "Windows x64", ".\\oxinwp.exe"],
    linux: ["linux-x86_64.tar.gz", "Linux x64", "./oxinwp"],
    macos: ["macos-aarch64.tar.gz", "Mac · Apple silicon", "./oxinwp"]
  };
  const release = document.querySelector(".release").href;
  function choose(platform) {
    const [filename, name, executable] = platforms[platform];
    const version = release.split("/").pop();
    for (const item of buttons) item.setAttribute("aria-pressed", item.dataset.platform === platform);
    archiveLink.href = release.replace("/tag/", "/download/") + "/oxinwp-" + version + "-" + filename;
    archiveLink.firstChild.textContent = "Download " + name + " ";
    document.getElementById("first").textContent = executable + " show gfs";
  }
  document.querySelector(".platforms").hidden = false;
  for (const button of buttons) button.addEventListener("click", () => choose(button.dataset.platform));
  const system = navigator.platform;
  choose(system.startsWith("Mac") ? "macos" : system.startsWith("Linux") ? "linux" : "windows");
}
