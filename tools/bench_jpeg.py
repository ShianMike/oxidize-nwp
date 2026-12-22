"""Benchmark two CLI binaries on the same synthetic lossless GRIB2 field.

Requires NumPy and Pillow with JPEG 2000. Supply the baseline executable,
the candidate executable, and a new scratch file for the generated message.
"""
import argparse
from io import BytesIO
import json
from pathlib import Path
from statistics import median
import struct
import subprocess
from time import perf_counter

import numpy as np
from PIL import Image


def section(tag, payload):
    return struct.pack(">IB", len(payload) + 5, tag) + payload


def message():
    nx, ny = 2048, 1536
    y, x = np.ogrid[:ny, :nx]
    values = ((3 * x + 2 * y + (x * y // 5000)) % 251).astype(np.uint8)
    stream = BytesIO()
    Image.fromarray(values).save(stream, "JPEG2000", no_jp2=True, irreversible=False)
    ident = bytes([0, 7, 0, 0, 2, 1, 1, 7, 233, 1, 1, 0, 0, 0, 0, 1])
    grid = bytearray(67)
    grid[9], grid[49] = 6, 48
    for offset, value in [(1, nx * ny), (25, nx), (29, ny), (41, (ny - 1) * 10000),
                          (54, (nx - 1) * 10000), (58, 10000), (62, 10000)]:
        struct.pack_into(">I", grid, offset, value)
    product = bytes([0] * 6 + [2, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 100, 0])
    product += struct.pack(">I", 85000) + bytes([255] * 6)
    packing = struct.pack(">IHfHHBBBB", nx * ny, 40, 0.0, 0, 0, 8, 0, 0, 255)
    parts = [ident, grid, product, packing, bytes([255]), stream.getvalue()]
    body = b"".join(section(n, data) for n, data in zip([1, 3, 4, 5, 6, 7], parts))
    header = struct.pack(">4s3xBQ", b"GRIB", 2, len(body) + 20)
    return header + body + b"7777", int(values[ny - 1 - 700, 1000])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("scratch", type=Path)
    args = parser.parse_args()
    data, expected = message()
    with args.scratch.open("xb") as f:
        f.write(data)
    binaries = [args.baseline, args.candidate]
    times = [[], []]
    for trial in range(10):
        for side in (trial % 2, 1 - trial % 2):
            command = [binaries[side].resolve(), "sample", args.scratch,
                       "--lat", "7", "--lon", "10", "--json"]
            t = perf_counter()
            output = subprocess.check_output(command)
            elapsed = perf_counter() - t
            sample = json.loads(output)[0]
            if sample["value"] != expected:
                raise ValueError(f"expected {expected}, got {sample!r}")
            if trial:
                times[side].append(elapsed * 1000)
    print(json.dumps(dict(bytes=len(data), expected=expected, samples_ms=times,
                          baseline_ms=median(times[0]), candidate_ms=median(times[1]))))


if __name__ == "__main__":
    main()
