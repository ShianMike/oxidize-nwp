"""Recheck recorded WeatherBench or ARCO-ERA5 point reads.

Usage: python tools/check_zarr.py target/release/oxinwp.exe [fuxi gencast ...]
Pass ARCO-ERA5 store names explicitly to check those fields. With no names,
check the WeatherBench list. Requires Python and the CLI. No data files are written.
"""
import csv
import json
import math
from pathlib import Path
import subprocess
import sys


def compare(executable, saved):
    args = [executable, "zarr", saved["store"], "--json", "--max-bytes", "4000000"]
    if saved["field"]:
        args.extend(["--field", saved["field"], "--lat", "14.6", "--lon", "120.98"])
    if saved["time_index"] == "31":
        args.extend(["--select", "time=31"])
    proc = subprocess.run(args, capture_output=True, text=True, timeout=120)
    if proc.returncode:
        if saved["status"] != "read" and "404" in proc.stderr:
            return "still unavailable"
        raise ValueError(proc.stderr.strip())
    if saved["status"] != "read":
        return "newly available, check this store"
    result = json.loads(proc.stdout)
    point = result["points"][0]
    if (point["value"] is None or not math.isclose(
            point["value"], float(saved["value"]), rel_tol=1e-7, abs_tol=1e-8)):
        raise ValueError("value changed")
    if (point["valid_time"] or "") != saved["valid_time"]:
        raise ValueError("valid time changed")
    return f"OK  {result['transfer']['bytes']} bytes"


def compare_arco(executable, saved):
    args = [executable, "zarr", saved["store"], "--field", saved["field"],
            "-r", saved["run_utc"], "--lat", saved["site_lat"], "--lon", saved["site_lon"],
            "--max-bytes", "1000000", "--json"]
    for name in ("hour", "level"):
        if saved[name]:
            args.extend(["--" + name, saved[name]])
    proc = subprocess.run(args, capture_output=True, text=True, timeout=120)
    if proc.returncode:
        raise ValueError(proc.stderr.strip())
    report = json.loads(proc.stdout)
    point, = report["points"]
    array = report["arrays"][saved["field"]]
    key = ".".join(str(point["indices"][dim] // n)
                   for dim, n in zip(array["dimensions"], array["chunks"]))
    if key != saved["chunk_key"] or point["valid_time"] != saved["valid_utc"]:
        raise ValueError("chunk or time changed")
    for axis, key in (("latitude", "cell_lat"), ("longitude", "cell_lon")):
        if not math.isclose(point["coordinates"][axis], float(saved[key]), abs_tol=1e-6):
            raise ValueError("cell changed")
    expected = float(saved["value"]) if saved["value"] else None
    if point["value"] != expected:
        raise ValueError(f"value changed from {expected} to {point['value']}")
    return f"OK  {report['transfer']['bytes']} bytes"


def main():
    exe, *folders = sys.argv[1:]
    docs = Path(__file__).resolve().parents[1] / "docs"
    sources = [("zarr-checks-2026-12-19.csv", compare)]
    if any(name.startswith("arco-era5") for name in folders):
        sources.append(("arco-checks-2026-12-21.csv", compare_arco))
    checked = failed = 0
    for file, check in sources:
        with (docs / file).open(encoding="utf-8") as data:
            for row in csv.DictReader(data):
                if folders and row["store"].split("/")[0] not in folders:
                    continue
                checked += 1
                try:
                    status = check(exe, row)
                except (ValueError, subprocess.TimeoutExpired) as error:
                    status = f"FAILED  {error}"
                    failed += 1
                print(row["store"], row["field"], status, flush=True)
    if not checked or failed:
        raise SystemExit(f"{failed} failed out of {checked} checked")


if __name__ == "__main__":
    main()
