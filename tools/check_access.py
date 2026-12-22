"""Compare all APS3 product field lists to the NCI catalogs for one cycle.

Run with Python 3.10+ and oxinwp. Only requests directory metadata. The
default run covers all archived domains. Other dates can have gaps.
"""

import argparse
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import PurePosixPath


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="oxinwp")
    parser.add_argument("--run", default="2023010100")
    args = parser.parse_args()

    def cli(*command):
        data = subprocess.check_output([args.cli, "--json", *command], timeout=90)
        return json.loads(data)

    def check(item):
        model, product, names = item
        source, = cli("urls", model, "-p", product, "-r", args.run)["sources"]
        root = "https://thredds.nci.org.au/thredds/fileServer/"
        if not source["url"].startswith(root + "wr45/ops_aps3/"):
            raise ValueError(f"unexpected source for {model} {product}")
        directory = PurePosixPath(source["url"][len(root):]).parent
        listing = cli("discover", "nci", str(directory))
        if listing["continuation"]:
            raise ValueError(f"incomplete listing for {directory}")
        files = {PurePosixPath(e["path"]) for e in listing["entries"] if not e["directory"]}
        found = {f.stem for f in files if f.parent == directory and f.suffix == ".nc"}
        if not found or not names:
            raise ValueError(f"empty field list for {directory}")
        missing, extra = set(names) - found, found - set(names)
        if missing or extra:
            return f"{model} {product} missing={sorted(missing)} unlisted={sorted(extra)}"
        return None

    products = []
    for model in cli("models"):
        name = model["id"]
        if name.startswith("access-") and not name.startswith("access-s2"):
            variables = cli("show", name)["variables"]
            products.extend((name, p, variables[p]) for p in model["products"])
    if not products:
        raise SystemExit("No APS3 products in this CLI build")
    with ThreadPoolExecutor(max_workers=2) as pool:
        errors = list(filter(None, pool.map(check, products)))
    if errors:
        raise SystemExit("\n".join(errors))
    fields = sum(len(names) for _, _, names in products)
    print(f"{len(products)} products and {fields} field names matched for {args.run}")


if __name__ == "__main__":
    main()
