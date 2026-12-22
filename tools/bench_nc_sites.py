"""Compare two CLI binaries on a small, reproducible NetCDF batch.

Requires NumPy and netCDF4. Supply a fresh directory for the two input files.
Time the full process and verify every returned value independently.
"""
import argparse
import json
from pathlib import Path
from statistics import median
import subprocess
from time import perf_counter

import netCDF4
import numpy as np


def fixture(folder):
    folder.mkdir()
    grid, sites = folder / "cells.nc", folder / "sites.json"
    n = 14_400
    with netCDF4.Dataset(grid, "w", format="NETCDF3_CLASSIC") as ds:
        ds.createDimension("lat", 2)
        ds.createDimension("lon", n)
        y = ds.createVariable("lat", "f8", ("lat",))
        y.units = "degrees_north"
        y[:] = [1, 0]
        x = ds.createVariable("lon", "f8", ("lon",))
        x.units = "degrees_east"
        x[:] = np.arange(n) * 360 / n
        ds.createVariable("cell", "i4", ("lat", "lon"))[:] = np.arange(2*n).reshape(2, n)
    indices = [(7919*i) % n for i in range(1024)]
    locations = [
        dict(id=str(i), latitude=1-i%2, longitude=(k*360/n+180)%360-180)
        for i, k in enumerate(indices)
    ]
    sites.write_text(json.dumps(locations), encoding="utf8")
    return grid, sites, [k+n*(i%2) for i, k in enumerate(indices)]


def measure(exe, grid, sites, expected):
    start = perf_counter()
    raw = subprocess.check_output([
        exe, "nc", grid, "--field", "cell", "--points", sites, "--json"
    ])
    elapsed = perf_counter() - start
    rows = json.loads(raw)["points"]
    if [r["selection"]["values"] for r in rows] != [[k] for k in expected]:
        raise ValueError(f"wrong cell or site order from {exe}")
    return elapsed * 1000, rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("scratch", type=Path)
    args = parser.parse_args()
    inputs = fixture(args.scratch)
    pair = [args.baseline.resolve(), args.candidate.resolve()]
    times = [[], []]
    for trial in range(8):
        results = []
        for i in ([0, 1] if trial % 2 == 0 else [1, 0]):
            elapsed, rows = measure(pair[i], *inputs)
            results.append(rows)
            if trial:
                times[i].append(elapsed)
        if results[0] != results[1]:
            raise ValueError("site reports differ")
    before, after = map(median, times)
    print(json.dumps(dict(sites=len(inputs[2]), baseline_ms=before,
                          candidate_ms=after, ratio=before/after, trials_ms=times)))


if __name__ == "__main__":
    main()
