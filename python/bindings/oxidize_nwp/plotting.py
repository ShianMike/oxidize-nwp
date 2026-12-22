"""Unit-aware color scales. Imports stay light until xarray draws a plot."""

# Label, output unit, colormap, thresholds and colorbar extensions.
_STYLES = {
    "temperature": ("Temperature", "°C", "RdYlBu_r", range(-40, 46, 5), "both"),
    "dewpoint": ("Dewpoint", "°C", "BrBG", range(-30, 31, 3), "both"),
    "temperature_anomaly": ("Temperature anomaly", "°C", "RdBu_r", range(-12, 13, 2), "both"),
    "pressure": ("Pressure", "hPa", "coolwarm", range(960, 1045, 4), "both"),
    "wind_speed": ("Wind speed", "m/s", "viridis",
                   (0, 2, 4, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50), "max"),
    "wind_gust": ("Wind gust", "m/s", "magma",
                  (0, 5, 10, 15, 20, 25, 30, 35, 40, 50, 60), "max"),
    "precipitation": ("Precipitation", "mm", "YlGnBu",
                      (0, .1, .5, 1, 2, 5, 10, 15, 25, 50, 75, 100, 150), "max"),
    "snow_depth": ("Snow depth", "cm", "BuPu", (0, 1, 2, 5, 10, 15, 25, 50, 75, 100), "max"),
    "relative_humidity": ("Relative humidity", "%", "BrBG", range(0, 101, 10), "neither"),
    "cloud_cover": ("Cloud cover", "%", "Greys", range(0, 101, 10), "neither"),
    "probability": ("Probability", "%", "plasma", range(0, 101, 10), "neither"),
    "reflectivity": ("Reflectivity", "dBZ", "turbo", range(-10, 76, 5), "both"),
    "cape": ("CAPE", "J/kg", "inferno",
             (0, 50, 100, 250, 500, 750, 1000, 1500, 2000, 3000, 4000, 5000), "max"),
    "visibility": ("Visibility", "km", "cividis", (0, .2, .5, 1, 2, 5, 8, 10, 16, 25), "max"),
}

# Map native units to (multiplier, offset) in the displayed unit.
_UNITS = {
    "°C": {"k": (1, -273.15), "kelvin": (1, -273.15), "degc": (1, 0),
           "c": (1, 0), "degree_celsius": (1, 0), "degrees_celsius": (1, 0),
           "degf": (5/9, -32*5/9), "°f": (5/9, -32*5/9)},
    "hPa": {"pa": (.01, 0), "mb": (1, 0), "mbar": (1, 0)},
    "m/s": {"ms-1": (1, 0), "kt": (1852/3600, 0), "knots": (1852/3600, 0),
            "km/h": (1/3.6, 0)},
    "mm": {"kgm-2": (1, 0), "kg/m2": (1, 0), "m": (1000, 0), "cm": (10, 0)},
    "cm": {"m": (100, 0), "mm": (.1, 0)},
    "%": {"1": (100, 0), "fraction": (100, 0), "percent": (1, 0)},
    "J/kg": {"jkg-1": (1, 0)},
    "km": {"m": (.001, 0)},
}


def plot_presets():
    """Return a fresh mapping of preset names to display units."""
    return {key: style[1] for key, style in _STYLES.items()}


def style(data, preset, options):
    if preset not in _STYLES:
        raise ValueError(f"unknown plot preset {preset!r}, choose from {', '.join(_STYLES)}")
    label, unit, cmap, levels, extend = _STYLES[preset]
    raw = data.attrs.get("units", "")
    key = str(raw).lower().replace(" ", "").replace("*", "").replace("^", "")
    conversion = (1, 0) if key == unit.lower() else _UNITS.get(unit, {}).get(key)
    if conversion is None:
        raise ValueError(f"{preset} requires units convertible to {unit}, got {raw!r}")
    scale, offset = conversion
    if preset == "temperature_anomaly":
        offset = 0
    # Keep lazy arrays lazy and never change the source attributes or values.
    if (scale, offset) != (1, 0):
        converted = data * scale + offset
        converted.attrs = data.attrs.copy()
        data = converted
    data = data.assign_attrs(units=unit, long_name=label)
    if "colors" not in options:
        options.setdefault("cmap", cmap)
    if not options.keys() & {"norm", "vmin", "vmax", "center", "robust"}:
        options.setdefault("levels", list(levels))
        options.setdefault("extend", extend)
    if options.get("add_colorbar", True):
        kw = dict(options.get("cbar_kwargs") or {})
        kw.setdefault("label", f"{label} [{unit}]")
        options["cbar_kwargs"] = kw
    return data
