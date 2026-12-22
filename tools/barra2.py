"""Refresh BARRA2 product codes and release directories from S3 metadata.

Run with Python 3.10+ and requests. Prints JSON only after validating all
variable directories. Run manually when the Bureau publishes new revisions.
"""

import concurrent.futures
import json
import re
import sys
import threading
import time
import xml.etree.ElementTree as ET

import requests


ROOT = "https://bom-opendata-climate.s3.ap-southeast-2.amazonaws.com/"
MODELS = {
    "AUS-11": ("hres", "BARRA-R2"),
    "AUST-11": ("hres", "BARRA-R2"),
    "AUS-22": ("eda", "BARRA-RE2"),
    "AUST-22": ("eda", "BARRA-RE2"),
    "AUST-04": ("hres", "BARRA-C2"),
}
LOCAL = threading.local()


def listing(prefix, *, files=False):
    if not hasattr(LOCAL, "session"):
        LOCAL.session = requests.Session()
    params = {"list-type": "2", "prefix": prefix, "delimiter": "/"}
    for attempt in range(4):
        try:
            time.sleep(0.14 * 2**attempt)
            with LOCAL.session.get(ROOT, params=params, timeout=20) as response:
                response.raise_for_status()
                root = ET.fromstring(response.content)
                break
        except (requests.RequestException, ET.ParseError):
            if attempt == 3:
                raise
    if root.findtext("{*}IsTruncated") == "true":
        raise ValueError(f"paginated directory: {prefix}")
    path = "{*}Contents/{*}Key" if files else "{*}CommonPrefixes/{*}Prefix"
    items = [tag.text.removeprefix(prefix).rstrip("/") for tag in root.findall(path)]
    items = [item for item in items if item]
    if not items:
        raise ValueError(f"empty directory: {prefix}")
    return items


def variable(item):
    grid, product, name, prefix = item
    versions = listing(prefix + name + "/")
    if not all(re.fullmatch(r"v[0-9]{8}", s) for s in versions):
        raise ValueError(versions)
    version = max(versions)
    return grid, product, name, version


def main():
    records = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        for grid, (run, model) in MODELS.items():
            base = f"BARRA2/output/reanalysis/{grid}/BOM/ERA5/historical/{run}/{model}/v1/"
            for product in listing(base):
                prefix = f"{base}{product}/"
                tasks = [(grid, product, name, prefix) for name in listing(prefix)]
                groups = {}
                for _, _, name, version in pool.map(variable, tasks):
                    groups.setdefault(version, []).append(name)
                records.setdefault(grid, {})[product] = groups
                print(grid, product, len(tasks), sorted(groups), file=sys.stderr, flush=True)
    print(json.dumps(records, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
