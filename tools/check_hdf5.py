"""Compare native range reads with netCDF4 on an in-memory, loopback fixture.

Run with Python 3.10+, netCDF4, NumPy and a built oxinwp binary.
Example: python tools/check_hdf5.py target/release/oxinwp.exe
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import re
import subprocess
import sys
import threading

import netCDF4
import numpy as np


def fixture():
    ds = netCDF4.Dataset("index-test", "w", format="NETCDF4", memory=4096)
    shape = (78, 4, 11, 15)
    dims = ("time", "level", "lat", "lon")
    for name, n in zip(dims, shape):
        ds.createDimension(name, n)
        ds.createVariable(name, "i4", (name,))[:] = np.arange(n)
    rng = np.random.default_rng(83)
    for field, kind in [("packed", "i2"), ("temp", "f4"), ("p", "f8"), ("sparse", "i4")]:
        v = ds.createVariable(field, kind, dims, fill_value=-9999,
                              chunksizes=(1, 1, 4, 6), zlib=True, shuffle=True,
                              fletcher32=True)
        values = rng.integers(-1000, 1000, size=shape, dtype="i2")
        if field == "sparse":
            v[::2] = values[::2]
        else:
            v[:] = values
        if field == "packed":
            v[0, 0, 0, 0] = -9999
            v[37, 1, 4, 6] = -9998
            v[77, 3, 10, 14] = 5000
            v.missing_value = np.int16(-9998)
            v.valid_range = np.array([-2000, 2000], "i2")
            v.scale_factor = 0.25
            v.add_offset = 250.0
    return bytes(ds.close())


class Ranges(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        match = re.fullmatch(r"bytes=(\d+)-(\d+)", self.headers.get("Range", ""))
        if not match or self.path != "/grid.nc":
            self.send_error(400)
            return
        start, end = map(int, match.groups())
        data = self.server.data
        end = min(end, len(data) - 1)
        if end < start:
            self.send_error(416)
            return
        self.send_response(206)
        self.send_header("ETag", '"stable"')
        self.send_header("Content-Range", f"bytes {start}-{end}/{len(data)}")
        self.send_header("Content-Length", str(end - start + 1))
        self.end_headers()
        self.wfile.write(data[start:end + 1])


def verify(exe, server):
    base = f"http://127.0.0.1:{server.server_port}/grid.nc"
    seen = 0
    with netCDF4.Dataset("index-test", "r", memory=server.data) as ds:
        blocks = [
            [(0, 0), (0, 0), (0, 0), (0, 0)],
            [(35, 39), (1, 3), (3, 8), (5, 13)],
            [(77, 77), (3, 3), (10, 10), (14, 14)],
            [(0, 77), (2, 2), (5, 5), (10, 10)],
        ]
        for name in ["packed", "temp", "p", "sparse"]:
            for spans in blocks:
                field = ds[name]
                selection = ",".join(f"{d}={a}..{b}" for d, (a, b)
                                     in zip(field.dimensions, spans))
                reference = field[tuple(slice(a, b + 1) for a, b in spans)]
                reference = np.ma.asarray(reference, dtype="f8").filled(np.nan).ravel()
                result = subprocess.run([exe, "nc", base, "--field", name,
                                         "--select", selection, "--values", "--json",
                                         "--max-bytes", str(len(server.data)), "--retries", "0"],
                                        text=True, capture_output=True, timeout=25)
                if result.returncode:
                    raise RuntimeError(f"{name} {selection} {result.stderr}")
                report = json.loads(result.stdout)
                actual = np.array(report["selection"]["values"], dtype="f8")
                np.testing.assert_array_equal(actual, reference)
                if report["selection"]["missing"] != int(np.isnan(reference).sum()):
                    raise ValueError("missing value count")
                if name != "sparse" and reference.size == 1 and report["transfer"]["requests"] > 9:
                    raise ValueError("single-cell read scanned the chunk index")
                seen += actual.size
    print(f"Matched {seen} values in 16 selections, {len(server.data)} fixture bytes")


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Ranges) as httpd:
        httpd.data = fixture()
        worker = threading.Thread(target=httpd.serve_forever, daemon=True)
        worker.start()
        try:
            verify(sys.argv[1], httpd)
        finally:
            httpd.shutdown()
            worker.join()
