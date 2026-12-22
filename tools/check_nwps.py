"""Compare NWPS footprints with live GRIB2 headers without saving wave files.

Run from the repository root. With no products, check every catalog grid.
Each footprint check reads a 192-byte range after cycle discovery. NOMADS retains recent cycles.
"""
import argparse
import json
from pathlib import Path
import re
import struct
import subprocess
import time
from urllib.request import Request, urlopen


def footprint(data):
    if data[:4] != b"GRIB" or data[7] != 2:
        raise ValueError("expected GRIB2")
    offset = 16
    for section in (1, 2):
        length, number = struct.unpack_from(">IB", data, offset)
        if number == section and length >= 5:
            offset += length
        elif section == 1:
            raise ValueError("missing identification section")
    grid = data[offset:]
    if len(grid) < 72 or grid[4] != 3 or grid[12:14] != bytes(2):
        raise ValueError("expected a latitude/longitude grid")
    if grid[38:42] != bytes(4) or grid[71] != 64:
        raise ValueError("unexpected angular unit or scan order")

    def degrees(index):
        raw = int.from_bytes(grid[index:index+4], "big")
        sign = -1 if raw >> 31 else 1
        return sign * (raw & 0x7fffffff) / 1e6

    bounds = [degrees(i) for i in (46, 50, 55, 59)]
    dx, dy = struct.unpack_from(">II", grid, 63)
    return bounds, dx*dy


def check(exe, product, run, expected):
    if run:
        command = ["urls", "nwps", "-p", product, "-r", run]
    else:
        command = ["latest", "nwps", "-p", product]
    result = json.loads(subprocess.check_output([exe, "--json", *command]))
    source = result["sources"][0] if run else result["availability"]["source"]
    url = source["url"]
    if not url.startswith("https://nomads.ncep.noaa.gov/pub/data/nccf/com/nwps/prod/"):
        raise ValueError("expected an NWPS URL on NOMADS")
    request = Request(url, headers={"Range": "bytes=0-191", "Accept-Encoding": "identity"})
    with urlopen(request, timeout=20) as response:
        if response.status != 206 or not response.headers.get("Content-Range", "").startswith("bytes 0-191/"):
            raise ValueError("server did not confirm the range")
        observed = footprint(response.read(192))
    if observed != expected:
        raise ValueError(f"expected {expected}, found {observed}")
    print(product, result["query"]["run"], "OK")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("products", nargs="*")
    parser.add_argument("--run", help="explicit UTC run YYYYMMDDHH, otherwise latest per office")
    args = parser.parse_args()
    text = Path("src/catalog/nwps.rs").read_text(encoding="utf8")
    grids = {
        product: ([float(v) for v in coords.split(",")], int(area))
        for product, coords, area in re.findall(
            r'"(\w+-cg\d+)" => \[([^\]]+)\], (\d+);', text
        )
    }
    if not grids or set(args.products) - grids.keys():
        parser.error("unknown products or no NWPS catalog found")
    failures = 0
    for number, key in enumerate(args.products or grids):
        if number:
            time.sleep(1)
        try:
            check(args.exe.resolve(), key, args.run, grids[key])
        except (OSError, ValueError, struct.error, subprocess.CalledProcessError) as error:
            failures += 1
            print(key, error)
    if failures:
        raise SystemExit(f"{failures} checks failed")


if __name__ == "__main__":
    main()
