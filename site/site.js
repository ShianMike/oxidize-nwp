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
  clear.addEventListener("click", () => {
    for (const input of Object.values(controls)) input.value = "";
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
