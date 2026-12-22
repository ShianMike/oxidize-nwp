"""Time sections of profiles from a single model run. Optional plotting imports are lazy."""

_UNITS = {
    "pressure_hpa": "hPa", "height_gpm": "gpm", "temperature_c": "degC",
    "u_ms": "m/s", "v_ms": "m/s", "wind_speed_ms": "m/s",
    "specific_humidity_g_kg": "g/kg", "relative_humidity_percent": "%",
    "dewpoint_c": "degC", "potential_temperature_k": "K",
    "equivalent_potential_temperature_k": "K", "virtual_temperature_k": "K",
    "vapor_pressure_deficit_hpa": "hPa", "mixing_ratio_g_kg": "g/kg",
    "lcl_pressure_hpa": "hPa", "lcl_temperature_c": "degC",
}


def time_height(profiles, *, heights=None, pressures=None):
    """Build an xarray Dataset at MSL heights in gpm or pressure levels in hPa.

    Pass the list of converted profiles from Client.bufkit(..., hours=[...]).
    Coordinates outside an individual column and gaps in height are masked.
    Time is UTC. The K index uses the full input column.
    """
    from datetime import datetime, timezone
    import numpy as np
    import xarray as xr
    from . import analyze

    if (heights is None) == (pressures is None):
        raise ValueError("choose either heights or pressures")
    z = "height_gpm" if heights is not None else "pressure_hpa"
    targets = np.asarray(heights if heights is not None else pressures, dtype=float)
    if (targets.ndim != 1 or not targets.size or not np.isfinite(targets).all()
            or (pressures is not None and (targets <= 0).any())
            or not (np.all(np.diff(targets) > 0) or np.all(np.diff(targets) < 0))):
        raise ValueError("expected finite, strictly monotone levels and positive pressure")

    def utc(text):
        value = datetime.fromisoformat(text.replace("Z", "+00:00"))
        if value.tzinfo is None:
            raise ValueError("profile time must specify an offset")
        return value.astimezone(timezone.utc).replace(tzinfo=None)

    rows = sorted(profiles, key=lambda p: utc(p["valid_time"]))
    if not rows:
        raise ValueError("no profiles")
    times = [utc(p["valid_time"]) for p in rows]
    if len(times) != len(set(times)):
        raise ValueError("duplicate valid time")

    def identity(p):
        return (p["latitude"], p["longitude"], utc(p["reference_time"]),
                p.get("perturbation_number"), p.get("member"), p.get("station"),
                p.get("member_index"), p.get("station_number"))

    origin = identity(rows[0])
    data = {name: np.full((len(rows), targets.size), np.nan) for name in _UNITS if name != z}
    k = np.full(len(rows), np.nan)
    for i, profile in enumerate(rows):
        if identity(profile) != origin:
            raise ValueError("profiles must share location, run and member")
        levels = profile["levels"]
        coords = [l.get(z) for l in levels]
        # Keep a gap where the height of an intervening level is unknown.
        valid = np.isin(targets, [v for v in coords if v is not None])
        for a, b in zip(coords, coords[1:]):
            if a is not None and b is not None:
                valid |= (targets > min(a, b)) & (targets < max(a, b))
        selected = targets[valid].tolist()
        result = analyze(levels, **({"heights": selected} if heights is not None
                                   else {"pressures": selected}))
        k[i] = result["k_index_c"]
        for j, level in zip(np.flatnonzero(valid), result["levels"]):
            for name, field in data.items():
                field[i, j] = level.get(name, level["diagnostics"].get(name))
    ds = xr.Dataset({name: (("time", z), v, {"units": _UNITS[name]}) for name, v in data.items()},
                    coords={"time": np.asarray(times, dtype="datetime64[us]"), z: targets,
                            "latitude": origin[0], "longitude": origin[1],
                            "reference_time": np.datetime64(origin[2], "us")})
    for name in ("station", "station_number", "member", "member_index", "perturbation_number"):
        if rows[0].get(name) is not None:
            ds.attrs[name] = rows[0][name]
    ds["time"].attrs["timezone"] = "UTC"
    ds[z].attrs["units"] = _UNITS[z]
    ds["k_index_c"] = ("time", k, {"units": "degC"})
    return ds


def plot_time_height(dataset, field="temperature_c", *, ax=None, **options):
    """Plot a time section. Return the xarray QuadMesh for further styling."""
    import matplotlib.pyplot as plt
    from matplotlib.dates import DateFormatter

    z = "height_gpm" if "height_gpm" in dataset.dims else "pressure_hpa"
    if dataset[field].dims != ("time", z) or min(dataset[field].shape) < 2:
        raise ValueError("a section needs at least two times and two levels")
    if ax is None:
        _, ax = plt.subplots(figsize=(10, 4), layout="constrained")
    plot = dataset[field].plot.pcolormesh(x="time", y=z, ax=ax, yincrease=z == "height_gpm",
                                          **options)
    ax.xaxis.set_major_formatter(DateFormatter("%d %b\n%H:%M", tz="UTC"))
    ax.set_xlabel("Valid time (UTC)")
    ax.set_ylabel("Height above MSL (gpm)" if z == "height_gpm" else "Pressure (hPa)")
    return plot
