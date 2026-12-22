"""Native model discovery, field selection and profile diagnostics."""

from .plotting import plot_presets
from .sections import plot_time_height, time_height
from ._oxidize_nwp import (
    __version__, ARCO_STORES, SEASONAL_STORES, BUFKIT_MODELS, MOS_MODELS, Client as _Client, models, urls, sample, profile, analyze,
    bufkit_file, local_arrays as _local_arrays, local_inventory, crop, subset, run_for, load_catalog,
)

__all__ = [
    "__version__", "ARCO_STORES", "SEASONAL_STORES", "BUFKIT_MODELS", "MOS_MODELS", "Client", "models", "urls", "sample", "profile", "analyze",
    "bufkit_file", "plot_presets", "time_height", "plot_time_height", "open_grib", "local_inventory", "crop", "subset", "run_for", "load_catalog",
]


def open_grib(path, *, fields=None, max_cells=16_777_216, bounds=None):
    """Read compatible fields from disk as an xarray Dataset. Field IDs start at 1."""
    from .arrays import dataset

    return dataset(_local_arrays(path, fields=fields, max_cells=max_cells), bounds)


class Client(_Client):
    """Shared Rust HTTP pool. The optional xarray dependencies load on first use."""

    def xarray(self, model, run, pattern, *, bounds=None, **options):
        """Read a GRIB field regex or one message number directly into xarray."""
        from .arrays import dataset

        buffers, transfer = self._arrays(model, run, pattern, **options)
        ds = dataset(buffers, bounds)
        ds.attrs.update(source=transfer["source"], url=transfer["url"],
                        transfer_bytes=transfer["bytes"], requests=transfer["requests"])
        return ds

    def terrain(self, model, run, *, pattern=":HGT:surface:", **options):
        """Select surface geopotential height, or supply another inventory pattern."""
        return self.xarray(model, run, pattern, **options)

    def inventory_frame(self, model, run, **options):
        """Return the matching inventory as a pandas DataFrame."""
        from pandas import DataFrame

        return DataFrame.from_records(self.inventory(model, run, **options),
                                      columns=["variable", "level", "offset", "length", "description"])

    def wait_for(self, model, run, *, polls=12, interval=60, **options):
        """Wait for an exact run. Only retry availability errors, never invalid input."""
        from time import sleep

        if not isinstance(polls, int) or not 1 <= polls <= 1440 or not 1 <= interval <= 86400:
            raise ValueError("set 1..1440 polls and 1..86400 seconds between polls")
        for attempt in range(polls):
            try:
                return self.probe(model, run, **options)
            except OSError as exc:
                if attempt + 1 == polls:
                    raise TimeoutError(f"{model} {run} unavailable after {polls} checks") from exc
                sleep(interval)

    def missing(self, model, runs, hours, **options):
        """Yield (run, hour, error) for unavailable or invalid requests."""
        for run, hour, result in self.batch(model, runs, hours, operation="probe",
                                            errors="return", **options):
            if isinstance(result, Exception):
                yield run, hour, result

    def batch(self, model, runs, hours, *, operation="inventory", workers=4,
              errors="raise", **options):
        """Yield ordered (run, hour, result) tuples with bounded work in flight.

        Use hours=None for Zarr analyses without a lead dimension.
        With errors='return', the result for a failed request is the exception.
        Use {run} and {hour} in the output path template for fetch operations.
        """
        from collections import deque
        from concurrent.futures import ThreadPoolExecutor
        from itertools import islice

        zarr = operation in {"zarr", "zarr_points"}
        if not zarr and operation not in {"probe", "point", "inventory", "xarray", "fetch"}:
            raise ValueError("expected probe, point, inventory, xarray, fetch, zarr or zarr_points")
        if not 1 <= workers <= 32 or errors not in {"raise", "return"}:
            raise ValueError("use 1..32 workers and errors='raise' or 'return'")
        if isinstance(runs, str):
            runs = [runs]
        if hours is None and zarr:
            hours = [None]
        else:
            hours = [hours] if isinstance(hours, int) else list(islice(hours, 4097))
        if not hours or len(hours) > 4096 or len(hours) != len(set(hours)):
            raise ValueError("supply 1..4096 unique forecast hours")
        if operation == "fetch":
            template = str(options.get("path", ""))
            if "{run}" not in template or "{hour}" not in template:
                raise ValueError("include {run} and {hour} in the path template")

        def call(run, hour):
            valid_hour = (zarr and hour is None) or (isinstance(hour, int) and not isinstance(hour, bool))
            if not isinstance(run, str) or not valid_hour:
                raise ValueError("supply timestamp strings and integer forecast hours")
            args = dict(options, hour=hour)
            if operation == "fetch":
                args["path"] = template.replace("{run}", run).replace("{hour}", str(hour))
            if zarr:
                return getattr(self, operation)(model, run=run, **args)
            return getattr(self, operation)(model, run, **args)

        pairs = ((run, hour) for run in runs for hour in hours)
        pending = deque()
        with ThreadPoolExecutor(max_workers=workers) as pool:
            while True:
                for run, hour in islice(pairs, workers - len(pending)):
                    pending.append((run, hour, pool.submit(call, run, hour)))
                if not pending:
                    return
                run, hour, future = pending.popleft()
                try:
                    result = future.result()
                except Exception as exc:
                    if errors == "raise":
                        for _, _, task in pending:
                            task.cancel()
                        raise
                    result = exc
                yield run, hour, result
                del result, future

    def series(self, model, runs, hours, pattern, *, max_total_cells=16_777_216, **options):
        """Concatenate compatible GRIB fields on a forecast axis with per-file provenance."""
        import xarray as xr

        frames = []
        expected = None
        cells = 0
        for run, hour, frame in self.batch(model, runs, hours, operation="xarray",
                                           pattern=pattern, **options):
            cells += sum(v.size for v in frame.data_vars.values())
            if cells > max_total_cells:
                raise ValueError("max_total_cells exceeded, reduce bounds or stream with batch")
            if "valid_time" not in frame.coords or "reference_time" not in frame.coords:
                raise ValueError("select fields with one initialization and one valid time")
            keys = ("variable", "units", "level_type", "level", "grid_relative",
                    "edition", "discipline", "category", "parameter_number", "center")
            signature = {n: tuple(v.attrs.get(k) for k in keys) for n, v in frame.data_vars.items()}
            if expected is None:
                expected = signature
            elif signature != expected:
                raise ValueError("incompatible variables, levels, units or frame")
            if frames:
                for coord in ("latitude", "longitude", "crs", "x", "y"):
                    if coord in frames[0].coords or coord in frame.coords:
                        if (coord not in frames[0].coords or coord not in frame.coords
                                or not frames[0][coord].variable.identical(frame[coord].variable)):
                            raise ValueError("different grids must be sampled separately")
            # Promote varying metadata to per-forecast coordinates.
            labels = {key: frame.coords[key].values for key in ("reference_time", "valid_time")}
            labels.update(frame.attrs, requested_run=run, forecast_hour=hour)
            frame = frame.drop_vars(["reference_time", "valid_time"])
            frame.attrs = {}
            for v in frame.data_vars.values():
                for key in ("valid_time", "reference_time", "field"):
                    v.attrs.pop(key, None)
            frames.append(frame.expand_dims(forecast=[len(frames)]).assign_coords(
                {key: ("forecast", [value]) for key, value in labels.items()}))
        if not frames:
            raise ValueError("supply at least one run")
        return xr.concat(frames, dim="forecast", join="exact", coords="minimal",
                         data_vars="all", compat="equals")
