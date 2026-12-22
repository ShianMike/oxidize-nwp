"""Compare cold four-neighbor lookups on a local regular GFS field."""
import argparse
import gc
import json
import statistics
import time
import tracemalloc

import numpy as np
from scipy.spatial import cKDTree

import oxidize_nwp as nwp
from oxidize_nwp.arrays import _regular_neighbors, _xyz


def measure(search):
    gc.collect()
    tracemalloc.start()
    search()
    peak = tracemalloc.get_traced_memory()[1]
    tracemalloc.stop()
    times = []
    for _ in range(5):
        start = time.perf_counter_ns()
        search()
        times.append((time.perf_counter_ns() - start) / 1e6)
    return dict(ms=times, median=statistics.median(times), peak_traced_bytes=peak)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path")
    args = parser.parse_args()
    field = nwp.open_grib(args.path, fields=[1], max_cells=1_100_000)
    y, x = field.latitude.values, field.longitude.values
    if (y.shape, x.shape) != ((721,), (1440,)):
        parser.error("use a 0.25 degree global GRIB file with 721 rows and 1440 columns")
    lat = np.array([14.6, 32.78, 60.173, 1.73, -83.78, 88.97, 10.11, -31.28])
    lon = np.array([120.98, -96.8, 24.947, 179.96, 179.99, 234.91, -179.91, -45.35])

    def full():
        v, w = np.broadcast_arrays(y[:, None], x)
        ok = np.flatnonzero(np.isfinite(v) & np.isfinite(w))
        tree = cKDTree(_xyz(v.flat[ok], w.flat[ok]))
        d, i = tree.query(_xyz(lat, lon), k=4)
        return d, ok[i]

    def axis():
        return _regular_neighbors(y, x, lat, lon, 4)

    distances, cells = axis()
    reference, expected = full()
    np.testing.assert_allclose(distances, reference, atol=1e-12, rtol=1e-12)
    np.testing.assert_array_equal(cells, expected)
    print(json.dumps(dict(axis=measure(axis), full=measure(full)), indent=2))


if __name__ == "__main__":
    main()
