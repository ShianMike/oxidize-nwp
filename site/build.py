"""Generate the static model directory from the same CLI users install."""
import argparse
import csv
import json
import re
import shutil
import subprocess
import tomllib
from html import escape
from pathlib import Path
from string import Template
from urllib.parse import urlsplit
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
GITHUB = "https://github.com/ShianMike/oxidize-nwp"
GUIDE = GITHUB + "/blob/main/docs"
CHECKS = ROOT / "docs/grid-checks-2026-12-19.csv"
FEATURED = ["gfs", "hrrr", "ifs", "gefs", "icon", "era5", "rrfs", "aifs"]
ARROW = '<svg class="out" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 13 13 3M4 3h9v9"/></svg>'
NEXT = '<svg class="next" viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3 5 5-5 5"/></svg>'
DOWNLOAD = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 2v11m-5-5 5 5 5-5M3 13v4h14v-4"/></svg>'


def schedule(m):
    if m["cycle_minutes"] < 60:
        return f'Every {m["cycle_minutes"]} min'
    hours = m["cycles"]
    if len(hours) > 8:
        return f"{len(hours)} runs/day"
    return "  ".join(f"{h:02}" for h in hours) or "Hourly"


def leads(m):
    start, end = m["first_hour"], m["max_hour"]
    return f"{start}–{end} h" if start != end else f"{start} h"


def read_models(cli):
    models = json.loads(subprocess.check_output([cli, "--json", "models"]))
    ids = set()
    for m in models:
        key = m["id"]
        if not re.fullmatch("[a-z0-9][a-z0-9-]*", key) or key in ids:
            raise ValueError(f"Invalid or duplicate model ID {key!r}")
        ids.add(key)
        if not m["products"] or urlsplit(m["docs"]).scheme != "https":
            raise ValueError(f"Check products or provider URL for {key}")
    if not ids:
        raise ValueError("Empty catalog")
    return sorted(models, key=lambda m: (
        FEATURED.index(m["id"]) if m["id"] in FEATURED else len(FEATURED), m["id"]
    ))


def examples(cli, models):
    # Recheck archived examples with the *offline* resolver. Sample dates from
    # historical checks are not necessarily still within provider retention.
    available = {(m["id"], p) for m in models for p in m["products"]}
    commands = {}
    with CHECKS.open(encoding="utf-8", newline="") as src:
        for row in csv.DictReader(src):
            key, product = row["model"], row["product"]
            run = row["run_utc_yyyymmddhh_or_yyyymmddhhmm"]
            lead = row["lead_hours"]
            if (key, product) not in available:
                continue
            if not (re.fullmatch(r"[a-zA-Z0-9_.-]+", product)
                    and re.fullmatch(r"[0-9]{10}([0-9]{2})?", run)
                    and re.fullmatch(r"[0-9]+", lead)):
                raise ValueError(f"Unexpected sample for {key}")
            args = ["urls", key, "-p", product, "-r", run, "-f", lead]
            resolved = subprocess.run([cli, "--json", *args], capture_output=True)
            if resolved.returncode:
                # Some products require extra selectors the CSV does not specify.
                continue
            result = json.loads(resolved.stdout)
            q = result["query"]
            if result["sources"] and (q["model"], q["product"]) == (key, product):
                commands[key, product] = "oxinwp " + " ".join(args)
    if ("hrrr", "sfc") not in commands or ("gfs", "pgrb2.0p25") not in commands:
        raise ValueError("Could not resolve core offline examples")
    return commands

def shell(base, title, summary, body, path=""):
    url = base + path
    prefix = "../" * path.count("/") or "./"
    schema = {
        "@context": "https://schema.org",
        "@type": "CollectionPage" if path == "models/" else "WebPage",
        "url": url, "name": title, "description": summary,
        "isPartOf": {"@type": "WebSite", "url": base, "name": "oxidize-nwp"},
        "about": {"@type": "SoftwareSourceCode", "name": "oxidize-nwp",
                  "programmingLanguage": "Rust", "codeRepository": GITHUB,
                  "license": GITHUB + "/blob/main/LICENSE"},
    }
    metadata = json.dumps(schema, ensure_ascii=False).replace("<", r"\u003c")
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(title)}</title>
<meta name="description" content="{escape(summary)}">
<link rel="canonical" href="{escape(url)}">
<meta property="og:title" content="{escape(title)}">
<meta property="og:description" content="{escape(summary)}">
<meta property="og:type" content="website">
<meta property="og:url" content="{escape(url)}">
<meta property="og:image" content="{escape(base)}preview.png">
<meta property="og:image:alt" content="oxidize-nwp with NOAA HRRR composite reflectivity">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#0c0d0e">
<link rel="icon" href="{prefix}logo.svg" type="image/svg+xml">
<link rel="preload" as="font" type="font/woff2" href="{prefix}fonts/barlow-condensed-latin-600-normal.woff2" crossorigin>
<link rel="stylesheet" href="{prefix}site.css">
{'' if path else '<link rel="stylesheet" href="home.css">'}
<script type="application/ld+json">{metadata}</script>
<script src="{prefix}site.js" defer></script>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header><nav class="wrap" aria-label="Main">
<a class="brand" href="{prefix}"><img src="{prefix}logo.svg" width="36" height="36" alt=""><span>oxidize-<b>nwp</b></span></a>
<a href="{prefix}models/">Models</a>
<a class="desktop" href="{prefix}#quickstart">Quickstart</a>
<a class="desktop" href="{prefix}#agents">For agents</a>
<a href="{GITHUB}#readme">Docs {ARROW}</a>
<a class="git" href="{GITHUB}">GitHub {ARROW}</a>
<a class="download" aria-label="Download CLI" href="{GITHUB}/releases/latest">{DOWNLOAD}Download<span> CLI</span></a>
</nav></header>
<main id="main">{body}</main>
<footer class="wrap"><span>oxidize-nwp · <a href="{GITHUB}/blob/main/LICENSE">MIT license</a></span>
<a href="{GUIDE}/sources.md#availability-limits">Coverage limits</a>
<a href="{GITHUB}/issues/new/choose">Report an issue</a>
<a href="{prefix}sitemap.xml">Sitemap</a></footer>
</body>
</html>
"""



def landing(base, models):
    version = VERSION
    template = Template((ROOT / "site/home.html").read_text(encoding="utf-8"))
    setup = (
        f"Install the oxidize-nwp CLI (oxinwp) v{version} for my user account. "
        "Reuse a matching installation if available. If I have Node.js 20+, npm and tar on Windows x64, "
        f"Linux x64 or Apple silicon, run `npm i -g oxinwp@{version}` with user permissions. "
        "Otherwise, download the archive for my OS "
        f"and CPU from {GITHUB}/releases/tag/v{version} and verify it against SHA256SUMS before extracting. "
        "Put oxinwp on my user PATH. Run `oxinwp --version` and `oxinwp --json show gfs`, "
        "then report the executable path and both results."
    )
    integration = (
        f"Integrate oxidize-nwp into this project. Inspect the code and read {base}llms.txt. "
        "If the weather data I need is unclear, ask me before editing. "
        "Use the Rust library, Python bindings or `oxinwp --json` to fit the existing stack. "
        "Limit downloads, preserve units and UTC timestamps, and handle missing values and errors. "
        "Add and run an offline test, then show me a working example."
    )
    body = template.substitute(
        repo=GITHUB, guide=GUIDE + "/workflows.md", arrow=ARROW, version=version,
        grids=len(models), providers=len({m["provider"] for m in models}),
        npm_install="npm i -g oxinwp",
        cargo_install=f"cargo install --git {GITHUB} --tag v{version} --locked oxinwp",
        first_command=command("oxinwp show gfs", "first"),
        setup_prompt=command(setup, "setup", "Copy installation prompt"),
        integration_prompt=command(integration, "integration", "Copy integration prompt"),
    )
    return shell(base, "oxidize-nwp | Weather data for the CLI and AI agents",
                 "Find GFS, HRRR and ECMWF weather data with oxinwp. Download selected fields or sample forecasts as JSON using the Rust CLI, Python or an AI agent.", body)


def table_row(m):
    key, provider = m["id"], escape(m["provider"])
    label = '<small>Archive</small>' if m["archive"] else ""
    extra = escape(" ".join(m["aliases"] + m["products"]))
    return f"""<tr data-terms="{extra}" data-provider="{provider}" data-type="{'archive' if m['archive'] else 'standard'}">
<th scope="row"><a href="{key}/">{key}</a></th>
<td class="name">{escape(m["name"])} {label}</td><td class="agency">{provider}</td>
<td class="cycle">{schedule(m)}</td><td class="range">{leads(m)}</td>
<td class="count">{len(m["products"])}</td><td class="go">{NEXT}</td></tr>"""


def catalog(base, models):
    providers = sorted({m["provider"] for m in models})
    options = "".join(f"<option>{escape(p)}</option>" for p in providers)
    total = sum(len(m["products"]) for m in models)
    rows = "\n".join(table_row(m) for m in models)
    body = f"""
<div class="mast"><div class="wrap">
<h1>Weather model catalog</h1>
<p>Explore {len(models):,} grids and {total:,} products from {len(providers)} providers.</p>
<a class="source" href="hrrr/">HRRR · Composite reflectivity {ARROW}</a>
</div></div>
<div class="wrap">
<search hidden>
<div class="tools">
<label class="find">
<svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/></svg>
<input id="query" type="search" aria-label="Search by model, provider or product" autocomplete="off" spellcheck="false" placeholder="Search models, providers or products">
<kbd>/</kbd></label>
<div class="select"><select id="provider" aria-label="Provider"><option value="">All providers</option>{options}</select>{NEXT}</div>
<div class="select"><select id="scope" aria-label="Grid type"><option value="">All grids</option>
<option value="standard">Exclude archives</option><option value="archive">Archives only</option></select>{NEXT}</div>
</div>
<div class="toolbar"><strong id="results" role="status">{len(models)} grids</strong>
<button type="button" id="clear" hidden>Clear filters</button>
<div class="sort">Sort by <select aria-label="Sort results" id="sort">
<option value="">Featured</option><option value="id">Model ID</option><option value="provider">Provider</option>
<option value="products">Most products</option></select>{NEXT}</div></div>
</search>
<noscript><p>Browse all grids or use your browser’s Find command. Enable JavaScript to filter this list.</p></noscript>
<div class="empty" hidden><h2>No matching grids</h2><p>Try a shorter name or clear the filters.</p></div>
<table aria-label="Weather model grids">
<thead><tr><th scope="col">Model ID</th><th class="name" scope="col">Grid name</th>
<th class="agency" scope="col">Provider</th><th class="cycle" scope="col">Runs (UTC)</th>
<th class="range" scope="col">Lead time</th><th class="count" scope="col">Products</th><th class="go" aria-label="Details"></th></tr></thead>
<tbody>{rows}</tbody>
</table>
<p class="note">Each ID identifies a grid or a model configuration. Some files contain several lead times.
Check <a href="{GUIDE}/sources.md#availability-limits">provider availability</a> before downloading.</p>
</div>"""
    return shell(base, "Weather model catalog for Rust and Python | oxidize-nwp",
                 f"Search {len(models)} weather grids by model, provider or product. Find NOAA GFS, HRRR, ECMWF IFS and more. Check UTC cycles and copy commands for the oxinwp CLI.", body, "models/")

def command(text, key, label=""):
    aria = f' aria-label="{escape(label)}"' if label else ""
    return f"""<div class="command"><code id="{key}">{escape(text)}</code>
<button class="copy" data-target="{key}"{aria} hidden>Copy</button></div>"""


def detail(base, m, commands):
    key = m["id"]
    title = m["name"]
    provider = escape(m["provider"])
    products = m["products"]
    hours = schedule(m) if len(m["cycles"]) <= 8 else "  ".join(f"{h:02}" for h in m["cycles"])
    id_text = f'<code>{key}</code>'
    if m["archive"]:
        id_text += ' <small>Archive</small>'
    aliases = ", ".join(m["aliases"])
    alias_info = f'<p>Also known as {escape(aliases)}</p>' if aliases else ""
    selectors = " ".join(f"<code>--{escape(item)}</code>" for item in m["options"])
    extra = f'<p>Additional options &nbsp; {selectors}</p>' if selectors else ""
    choices = [(p, commands.get((key, p))) for p in products]
    buttons = []
    sample = next((c for _, c in choices if c), "")
    for i, (product, cmd) in enumerate(choices):
        label = escape(product)
        if i == 0:
            label += " <span>default</span>"
        if cmd:
            selected = "true" if cmd == sample else "false"
            buttons.append(f'<button disabled aria-pressed="{selected}" data-command="{escape(cmd)}">{label}</button>')
        else:
            buttons.append(f'<span class="plain">{label}</span>')
    example = ""
    if sample:
        example = f"""
<h2>Resolve file URLs</h2>
{command(sample, "urls")}
<p class="note">This command builds URLs offline using an example run from the
<a href="{GITHUB}/blob/main/docs/{CHECKS.name}">archive checks</a>.
The provider may no longer retain that run.</p>"""
    notes = f'<p>{escape(m["notes"])}</p>' if m["notes"] else ""
    steps = f' at {m["step"]} h intervals' if m["max_hour"] > m["first_hour"] else ""
    intro = "Select a product to update the example." if sample else ""
    if sample and any(not c for _, c in choices):
        intro += " Only products with a verified example are selectable."
    body = f"""
<div class="wrap detail">
<a class="back" href="../">{NEXT} Weather model catalog</a>
<div class="heading">{id_text}</div>
<h1>{escape(title)}</h1>
<a class="provider" href="{escape(m['docs'])}">{provider} documentation {ARROW}</a>
{alias_info}
<dl>
<div><dt>Runs (UTC)</dt><dd>{hours}</dd></div>
<div><dt>Lead time</dt><dd>{leads(m)}{steps}</dd></div>
<div><dt>Products</dt><dd>{len(products)}</dd></div>
</dl>
{notes}
<p class="note">These ranges span all products. Forecast hours can vary by cycle, and one file can contain multiple times.</p>
<h2>Inspect this grid</h2>
{command("oxinwp show " + key, "show")}
{extra}
<h2>Products</h2>
<p class="hint" hidden>{intro}</p>
<div class="products">{"".join(buttons)}</div>
{example}
<p class="note">Use the <a href="{GITHUB}#start-with-a-small-forecast">setup guide</a> to install oxinwp or
<a href="{GUIDE}/workflows.md#python">explore the Python bindings</a>.</p>
</div>"""
    return shell(base, f"{key.upper()} · {title} | oxidize-nwp",
                 f'{m["provider"]} {key.upper()} ({title}). Check UTC runs, lead times and {len(products)} product'
                 + ("s" if len(products) != 1 else "") + " with the oxinwp CLI. Find provider documentation and command examples.",
                 body, f"models/{key}/")


def write_site(dest, base, models, commands):
    if dest.exists() and any(dest.iterdir()):
        raise ValueError(f"Choose an empty output folder to avoid publishing stale files: {dest}")
    dest.mkdir(parents=True, exist_ok=True)
    for name in ("banner.svg", "logo.svg"):
        shutil.copyfile(ROOT / "assets" / name, dest / name)
    for name in ("site.css", "site.js", "preview.png", "bars.svg", "wind.js", "wind.json", "home.css", "_headers"):
        shutil.copyfile(ROOT / "site" / name, dest / name)
    shutil.copytree(ROOT / "site/fonts", dest / "fonts")
    sitemap = ET.Element("urlset", xmlns="http://www.sitemaps.org/schemas/sitemap/0.9")
    pages = {"": landing(base, models), "models/": catalog(base, models)}
    pages.update({f'models/{m["id"]}/': detail(base, m, commands) for m in models})
    for path, html in pages.items():
        folder = dest / path
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "index.html").write_text(html, encoding="utf-8", newline="\n")
        ET.SubElement(ET.SubElement(sitemap, "url"), "loc").text = base + path
    text = (ROOT / "site/llms.txt").read_text(encoding="utf-8").replace("@BASE@", base)
    (dest / "llms.txt").write_text(text, encoding="utf-8")
    (dest / "models.json").write_text(json.dumps(models, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    (dest / "robots.txt").write_text(f"User-agent: *\nAllow: /\nSitemap: {base}sitemap.xml\n", encoding="utf-8")
    (dest / "404.html").write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="robots" content="noindex">'
        '<title>Page not found | oxidize-nwp</title><link rel="stylesheet" href="/site.css">'
        '<main class="wrap detail"><h1>Page not found</h1><p><a href="/models/">Search the model catalog</a>'
        ' or <a href="/">go home</a>.</p></main></html>', encoding="utf-8")
    ET.ElementTree(sitemap).write(dest / "sitemap.xml", encoding="utf-8", xml_declaration=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--base-url", required=True)
    args = parser.parse_args()
    url = urlsplit(args.base_url)
    if (url.scheme != "https" or not url.hostname or url.query or url.fragment
            or url.username or url.password or url.path not in ("", "/")):
        parser.error("Provide the HTTPS origin of the site")
    cli = args.cli.resolve(strict=True)
    models = read_models(cli)
    commands = examples(cli, models)
    write_site(args.output, args.base_url.rstrip("/") + "/", models, commands)
    print(f"Generated {len(models)} model pages with {len(commands)} offline examples.")


if __name__ == "__main__":
    main()
