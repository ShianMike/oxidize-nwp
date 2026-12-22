"""Check one or more recorded daily forecast samples without saving field chunks.

python tools/check_seasonal.py target/release/oxinwp.exe [store ...] [--reference]
The default checks the Rust CLI against the recorded samples. --reference also
reads prefixes from the same snapshots with icechunk, zarr, numpy and zstandard.
"""
import argparse
import asyncio
import csv
from datetime import datetime, timedelta
import json
from pathlib import Path
import struct
import subprocess


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sample(exe, row):
    args = [exe, "--json", "zarr", row["store"], "--field", row["field"],
            "-r", row["run"], "-f", row["hour"], "--member", row["member"],
            "--lat", row["lat"], "--lon", row["lon"], "--max-bytes", "2500000"]
    if row["level_hpa"]:
        args += ["--level", row["level_hpa"]]
    result = json.loads(subprocess.check_output(args, timeout=120))
    point, = result["points"]
    start = datetime.strptime(row["run"], "%Y%m%d%H")
    valid = start + timedelta(hours=int(row["hour"]))
    require(point["time"] == start.isoformat() + "Z", "initialization")
    require(point["valid_time"] == valid.isoformat() + "Z", "valid time")
    for name, col in [("lat", "grid_lat"), ("lon", "grid_lon"), ("number", "member"),
                      ("pressure_level", "level_hpa")]:
        if row[col]:
            require(point["coordinates"][name] == float(row[col]), name)
    require(point["value"] == float(row["value"]), "value changed")
    transfer = result["transfer"]
    require(transfer["bytes"] <= 2500000 and transfer["field_bytes"] <
            transfer["field_object_bytes"], "expected a bounded partial read")
    return point, transfer


def open_snapshot(bucket, prefix, snapshot):
    import icechunk
    import zarr

    storage = icechunk.s3_storage(bucket=bucket, prefix=prefix, region="us-east-2", anonymous=True)
    repo = icechunk.Repository.open(storage)
    session = repo.readonly_session(snapshot_id=snapshot)
    return zarr.open_group(store=session.store, mode="r", zarr_format=3)


async def reference(cache, row, point, snapshot):
    import numpy as np
    import zarr
    from zarr.abc.store import RangeByteRequest
    import zstandard

    name = row["store"]
    if name.startswith("seas5"):
        bucket = "planette-c3s-seasonal-forecasts"
        prefix = "seas5_ic/" + ("hindcast" if "hindcast" in name else "forecast")
    else:
        bucket = "planette-ifs-46-day"
        prefix = "reforecasts" if "reforecast" in name else "forecasts"
    grid = "1platx1plon" if name.startswith("seas5") or name.endswith("-ocean") else "1p5latx1p5lon"
    folder = ("pressure/" if name.endswith("-pl") else "single/") + grid
    key = (bucket, prefix, snapshot)
    if key not in cache:
        cache[key] = open_snapshot(*key)
    root = cache[key]
    if (key, folder) not in cache:
        group = root[folder]
        axes = {d: group[d][:] for d in point["coordinates"]}
        base = datetime.fromisoformat(group["init_time"].attrs["units"].split(" since ")[1])
        cache[key, folder] = group, axes, base
    group, axes, base = cache[key, folder]
    field = group[row["field"]]
    target = dict(lat=float(row["lat"]), lon=float(row["lon"]), number=int(row["member"]),
                  init_time=(datetime.strptime(row["run"], "%Y%m%d%H") - base).days,
                  lead=int(row["hour"]) / 24, pressure_level=float(row["level_hpa"] or 0))
    indices = {d: int(np.abs(axes[d] - target[d]).argmin()) for d in field.metadata.dimension_names}
    require(indices == point["indices"], "reference indices differ")
    for d, i in indices.items():
        require(float(axes[d][i]) == point["coordinates"][d], "reference axis " + d)
    require(field.dtype == np.dtype("<f4"), "expected little-endian float32")
    slots = [divmod(i, n) for i, n in zip(indices.values(), field.chunks)]
    path = field.path + "/c/" + "/".join(str(q) for q, _ in slots)
    cell = tuple(r for _, r in slots)
    offset = int(np.ravel_multi_index(cell, field.chunks)) * 4
    require(offset < 1000000, "sample outside reference prefix budget")
    body = await root.store.get(path, zarr.core.buffer.default_buffer_prototype(),
                                RangeByteRequest(0, offset + 140000))
    require(body is not None, "missing reference chunk")
    raw = zstandard.ZstdDecompressor().decompressobj().decompress(body.to_bytes())
    require(struct.unpack_from("<f", raw, offset)[0] == point["value"], "reference value differs")


async def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe")
    parser.add_argument("stores", nargs="*")
    parser.add_argument("--reference", action="store_true")
    args = parser.parse_args()
    path = Path(__file__).resolve().parents[1] / "docs" / "seasonal-checks-2026-12-22.csv"
    with path.open(encoding="utf8", newline="") as f:
        rows = list(csv.DictReader(f))
    missing = set(args.stores) - {r["store"] for r in rows}
    if missing:
        parser.error(f"unknown stores {sorted(missing)}")
    count = total = 0
    cache = {}
    for row in rows:
        if args.stores and row["store"] not in args.stores:
            continue
        try:
            point, transfer = sample(args.exe, row)
            if args.reference:
                await reference(cache, row, point, transfer["snapshot"])
        except Exception as exc:
            raise RuntimeError(f"{row['store']} {row['field']}") from exc
        total += transfer["bytes"]
        count += 1
    print(f"{count} samples matched, {total:,} CLI response bytes")


if __name__ == "__main__":
    asyncio.run(main())
