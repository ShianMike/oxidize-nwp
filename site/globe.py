"""Pack the exported GFS land and wind grids for the homepage."""

import base64
import csv
import json
import sys
from pathlib import Path

RUN = "2025-01-01T00:00:00Z"


def cells(source):
    with source.open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            if row["reference_time"] != RUN or row["valid_time"] != RUN:
                raise ValueError("Unexpected GFS cycle or lead")
            yield row["variable"], int(row["row"]), int(row["column"]), float(row["value"])


def encode(rows):
    return [base64.b64encode(row).decode("ascii") for row in rows]


def pack(land_file, wind_file):
    # The GFS grids start at 90 N, 0 E. Rows go east, then south.
    land = [bytearray(90) for _ in range(361)]
    count = 0
    for name, y, x, value in cells(land_file):
        if name not in ("2.0.0", "LAND") or (y, x) != divmod(count, 720):
            raise ValueError("Expected the 0.5 degree GFS land mask")
        if value >= 0.5:
            land[y][x // 8] |= 1 << (x % 8)
        count += 1
    if count != 720 * 361:
        raise ValueError("Incomplete land mask")

    # Keep every second point in both directions and store whole m/s.
    winds = {"UGRD": [], "VGRD": []}
    for name, y, x, value in cells(wind_file):
        if y % 2 or x % 2:
            continue
        rows = winds[name]
        if x == 0:
            rows.append(bytearray())
        if y // 2 != len(rows) - 1 or x // 2 != len(rows[-1]):
            raise ValueError("Expected the 1 degree GFS wind field")
        rows[-1].append(128 + round(value))
    if any(len(rows) != 91 or len(rows[-1]) != 180 for rows in winds.values()):
        raise ValueError("Incomplete wind field")

    return {
        "model": "gfs", "run": RUN, "hour": 0, "pressureHpa": 250,
        "land": encode(land), "u": encode(winds["UGRD"]), "v": encode(winds["VGRD"]),
    }


if __name__ == "__main__":
    data = pack(Path(sys.argv[1]), Path(sys.argv[2]))
    Path(__file__).with_name("wind.json").write_text(
        json.dumps(data, indent=2) + "\n", encoding="ascii", newline="\n"
    )
