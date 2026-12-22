"""Compare sequential, concurrent and grouped ERA5 reads using an installed wheel.

Run from any folder with python tools/bench_zarr_sites.py. Uses the public 850 hPa
temperature archive, the five example cities and one shared HTTP client. The
experiment makes live requests and writes no forecast files.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
from statistics import median
from time import perf_counter

import oxidize_nwp as nwp


def main():
    path = Path(__file__).resolve().parents[1] / "examples" / "locations.json"
    sites = json.loads(path.read_text(encoding="utf8"))
    locations = [(s["id"], s["latitude"], s["longitude"]) for s in sites]
    client = nwp.Client()
    args = ("arco-era5", "temperature")
    options = dict(run="2025010100", level=850, max_bytes=1_000_000)

    def one(site):
        return client.zarr(*args, site["latitude"], site["longitude"], **options)

    def measure(mode, executor):
        start = perf_counter()
        if mode == "grouped":
            report = client.zarr_points(*args, locations, **options)
            elapsed = perf_counter() - start
            if [row["site"] for row in report["points"]] != sites:
                raise ValueError("site identity or order changed")
            points = [row["samples"] for row in report["points"]]
            reports = [report]
        else:
            read = executor.map if mode == "concurrent" else map
            reports = list(read(one, sites))
            elapsed = perf_counter() - start
            points = [report["points"] for report in reports]
        if not all(len(p) == 1 and p[0]["value"] is not None
                   and math.isfinite(p[0]["value"]) for p in points):
            raise ValueError("expected one finite value at each site")
        totals = {k: sum(r["transfer"][k] for r in reports) for k in ("bytes", "requests")}
        return points, dict(seconds=elapsed, **totals)

    modes = ["sequential", "concurrent", "grouped"]
    trials = {m: [] for m in modes}
    expected = None
    with ThreadPoolExecutor(max_workers=len(sites)) as pool:
        # One warmup, then each mode runs first, second and third once.
        for i in [-1, 0, 1, 2]:
            for mode in modes[i:] + modes[:i]:
                points, metrics = measure(mode, pool)
                if expected is None:
                    expected = points
                if points != expected:
                    raise ValueError(f"samples differ for {mode}")
                if i >= 0:
                    trials[mode].append(metrics)
    times = {mode: median(t["seconds"] for t in data) for mode, data in trials.items()}
    print(json.dumps(dict(sites=len(sites), trials=trials, median_seconds=times), indent=2))


if __name__ == "__main__":
    main()
