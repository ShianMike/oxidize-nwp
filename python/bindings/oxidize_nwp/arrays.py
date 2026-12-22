"""Optional labeled arrays. Importing this module registers Dataset.oxinwp."""
import numpy as np
import xarray as xr
from pyproj import CRS, Proj, Transformer


def _longitude(values):
    return (values + 180.0) % 360.0 - 180.0


def _coordinates(info):
    x, y = np.asarray(info["x"]), np.asarray(info["y"])
    if info["mapping"]:
        mapping = info["mapping"]
        crs = CRS.from_cf(mapping)
        proj = Transformer.from_crs(crs, crs.geodetic_crs, always_xy=True)
        lon, lat = proj.transform(*np.meshgrid(x, y))
        coords = {
            "x": ("x", x, {"units": "m", "standard_name": "projection_x_coordinate"}),
            "y": ("y", y, {"units": "m", "standard_name": "projection_y_coordinate"}),
            "latitude": (("y", "x"), lat),
            "longitude": (("y", "x"), lon),
            "crs": xr.DataArray(0, attrs={**mapping, "crs_wkt": crs.to_wkt()}),
        }
    else:
        coords = {"latitude": ("y", y), "longitude": ("x", x)}
    return coords


def dataset(buffers, bounds=None):
    """Wrap immutable native f32 field buffers without per-cell Python objects."""
    info, blocks = buffers
    coords = _coordinates(info)
    fields = {}
    for field, block in zip(info["fields"], blocks, strict=True):
        meta = field["metadata"]
        name = meta["variable"]
        if name in fields or name in coords:
            name = f"{name}_{meta['field']}"
        while name in fields or name in coords:
            name += "_"
        attrs = {k: v for k, v in meta.items() if v is not None}
        attrs["long_name"] = meta["description"]
        if field["units"]:
            attrs["units"] = field["units"]
        if field["grid_relative"] is not None:
            attrs["grid_relative"] = int(field["grid_relative"])
        if info["mapping"]:
            attrs["grid_mapping"] = "crs"
        shape = (meta["height"], meta["width"])
        fields[name] = (("y", "x"), np.frombuffer(block, dtype=np.float32).reshape(shape), attrs)
    for key in ("reference_time", "valid_time"):
        times = {v[2].get(key) for v in fields.values()}
        if len(times) == 1 and None not in times:
            coords[key] = np.datetime64(times.pop().removesuffix("Z"), "ns")
    ds = xr.Dataset(fields, coords)
    ds.latitude.attrs.update(units="degrees_north", standard_name="latitude")
    ds.longitude.attrs.update(units="degrees_east", standard_name="longitude")
    return ds if bounds is None else ds.oxinwp.crop(*bounds)


def _xyz(lat, lon):
    a, b = np.radians(lat), np.radians(lon)
    c = np.cos(a)
    return np.column_stack((c * np.cos(b), c * np.sin(b), np.sin(a)))


def _regular_neighbors(y, x, lat, lon, k):
    """Exact spherical search with O(rows + columns + k²) scratch per site.

    On every row the closest column has the smallest longitude separation.
    A row whose closest cell ranks below k other rows cannot contribute.
    The same bound excludes columns with k closer longitudes on that row.
    """
    y = np.radians(np.asarray(y, dtype=float))
    x = np.asarray(x, dtype=float)
    if k > y.size * x.size or not np.isfinite(y).all() or not np.isfinite(x).all():
        raise ValueError("too few cells or invalid axes")
    results = np.empty((lat.size, k), dtype=float)
    indices = np.empty((lat.size, k), dtype=np.intp)
    ny, nx = min(k, y.size), min(k, x.size)
    cos_y = np.cos(y)
    for i, (a, b) in enumerate(zip(np.radians(lat), lon, strict=True)):
        dx = np.sin(np.radians(_longitude(x - b)) * 0.5)**2
        dy = np.sin((y - a) * 0.5)**2
        scale = np.cos(a) * cos_y
        cols = np.argpartition(dx, nx - 1)[:nx]
        rows = np.argpartition(dy + scale * dx[cols].min(), ny - 1)[:ny]
        hav = dy[rows, None] + scale[rows, None] * dx[cols]
        best = np.argpartition(hav.ravel(), k - 1)[:k]
        best = best[np.argsort(hav.ravel()[best])]
        results[i] = 2 * np.sqrt(hav.ravel()[best])
        indices[i] = rows[best // nx] * x.size + cols[best % nx]
    return results, indices


@xr.register_dataset_accessor("oxinwp")
class Grid:
    """Coordinate and sampling tools for latitude/longitude grids."""

    def __init__(self, obj):
        self._ds = obj
        self._index = None

    @property
    def crs(self):
        """Return the encoded projected CRS, or None for unprojected axes."""
        return CRS.from_cf(self._ds.crs.attrs) if "crs" in self._ds.coords else None

    @property
    def cartopy_crs(self):
        """Return a Cartopy projection for native x/y or longitude/latitude."""
        try:
            import cartopy.crs as ccrs
        except ImportError as exc:
            raise ImportError("install oxidize-nwp[map] for Cartopy support") from exc
        if "crs" not in self._ds.coords:
            return ccrs.PlateCarree()
        attrs = self._ds.crs.attrs
        kind = attrs.get("grid_mapping_name")
        if kind not in {"lambert_conformal_conic", "polar_stereographic"}:
            raise ValueError(f"unsupported Cartopy grid mapping {kind!r}")
        ellipsoid = self.crs.ellipsoid
        globe = ccrs.Globe(ellipse=None, semimajor_axis=ellipsoid.semi_major_metre,
                           semiminor_axis=ellipsoid.semi_minor_metre)
        origin = attrs["latitude_of_projection_origin"]
        options = dict(globe=globe, central_latitude=origin,
                       false_easting=attrs.get("false_easting", 0.0),
                       false_northing=attrs.get("false_northing", 0.0))
        if kind == "polar_stereographic":
            return ccrs.Stereographic(
                central_longitude=attrs["straight_vertical_longitude_from_pole"],
                true_scale_latitude=attrs["standard_parallel"], **options)
        parallels = tuple(np.atleast_1d(attrs["standard_parallel"]))
        return ccrs.LambertConformal(
            central_longitude=attrs["longitude_of_central_meridian"],
            standard_parallels=parallels, cutoff=-30 if parallels[0] >= 0 else 30,
            **options)

    @property
    def center(self):
        """Return the middle cell's latitude and longitude, in degrees."""
        lat, lon = xr.broadcast(self._ds.latitude, self._ds.longitude)
        key = tuple(n // 2 for n in lat.shape)
        return float(lat.values[key]), float(lon.values[key])

    def longitudes(self, convention=180):
        """Wrap longitude to [-180, 180) or [0, 360) without reordering cells."""
        if convention not in (180, 360):
            raise ValueError("expected 180 or 360")
        x = self._ds.longitude
        lon = _longitude(x) if convention == 180 else x % 360
        lon.attrs = x.attrs.copy()
        return self._ds.assign_coords(longitude=lon)

    def crop(self, west, south, east, north):
        """Select cell centres, masking corners and allowing a date-line crossing."""
        if not (-180 <= west <= 180 and -180 <= east <= 180 and -90 <= south <= north <= 90):
            raise ValueError("invalid west, south, east, north bounds")
        ds = self._ds
        lon = _longitude(ds.longitude)
        westward = (lon >= west) | ((lon == -180) & (west == 180))
        eastward = (lon <= east) | ((lon == -180) & (east == 180))
        inside = westward & eastward if west <= east else westward | eastward
        band = (ds.latitude >= south) & (ds.latitude <= north)
        if band.ndim == inside.ndim == 1 and band.dims != inside.dims:
            if not band.any() or not inside.any():
                raise ValueError("no cells inside bounds")
            return ds.isel({band.dims[0]: band, inside.dims[0]: inside})
        within = band & inside
        if not within.any():
            raise ValueError("no cells inside bounds")
        cropped = ds.where(within, drop=True)
        return cropped.assign_coords(latitude=ds.latitude.where(within, drop=True),
                                     longitude=ds.longitude.where(within, drop=True))

    def boundary(self):
        """Return a closed, unwrapped (longitude, latitude) cell-centre perimeter."""
        lat, lon = xr.broadcast(self._ds.latitude, self._ds.longitude)

        def edge(a):
            v = a.values
            return np.concatenate((v[0], v[1:, -1], v[-1, -2::-1], v[-2::-1, 0]))
        return np.column_stack((np.unwrap(edge(lon), period=360), edge(lat)))

    def with_wind(self, u="UGRD", v="VGRD", *, grid_relative=None):
        """Add speed and meteorological direction from matching u and v fields."""
        ds = self._ds
        a, b = ds[u], ds[v]
        keys = ("units", "valid_time", "reference_time", "level_type", "level", "grid_relative")
        if a.dims != b.dims or any(a.attrs.get(k) != b.attrs.get(k) for k in keys):
            raise ValueError("wind components must have matching axes, units, level, frame and time")
        if grid_relative is None:
            grid_relative = a.attrs.get("grid_relative")
        if grid_relative is None:
            raise ValueError("specify grid_relative for unlabelled components")
        speed = np.hypot(a, b)
        direction = 270.0 - np.degrees(np.arctan2(b, a))
        if grid_relative:
            if self.crs is None:
                raise ValueError("grid-relative vectors require a projected CRS")
            factors = Proj(self.crs).get_factors(ds.longitude.values, ds.latitude.values)
            direction = direction + xr.DataArray(factors.meridian_convergence, dims=ds.longitude.dims)
        direction = (direction % 360).where(speed > 0)
        speed.attrs = {"standard_name": "wind_speed"}
        if a.attrs.get("units"):
            speed.attrs["units"] = a.attrs["units"]
        direction.attrs = {"standard_name": "wind_from_direction", "units": "degree"}
        return ds.assign(wind_speed=speed, wind_direction=direction)

    def pick_points(self, locations, *, k=None, method="nearest", max_distance_km=None, power=1.0):
        """Query (id, latitude, longitude) triples with spherical nearest or IDW.

        Reuse the same accessor for multiple queries on unchanged coordinates.
        The tree stays in memory only for the lifetime of this dataset.
        """
        from itertools import islice

        if method not in ("nearest", "idw"):
            raise ValueError("method must be nearest or idw")
        k = (4 if method == "idw" else 1) if k is None else k
        if not isinstance(k, int) or not 1 <= k <= 128 or not 0 < power <= 16:
            raise ValueError("use 1..128 neighbors and power in (0,16]")
        if max_distance_km is not None and not 0 <= max_distance_km < np.inf:
            raise ValueError("invalid distance limit")
        rows = list(islice(locations, 100_001))
        if not 1 <= len(rows) <= 100_000:
            raise ValueError("supply 1..100000 sites")
        ids, lat, lon = zip(*rows, strict=True)
        lat, lon = np.asarray(lat, dtype=float), np.asarray(lon, dtype=float)
        if (len(set(ids)) != len(ids) or not np.all(np.abs(lat) <= 90)
                or not np.all((lon >= -180) & (lon <= 360))):
            raise ValueError("supply unique site IDs and valid coordinates")
        ds = self._ds
        y, x = ds.latitude, ds.longitude
        if y.ndim == x.ndim == 1 and y.dims != x.dims:
            dims, shape = y.dims + x.dims, (y.size, x.size)
            chord, index = _regular_neighbors(y, x, lat, lon, k)
        else:
            if self._index is None:
                from scipy.spatial import cKDTree
                y, x = xr.broadcast(y, x)
                if y.ndim != 2 or y.size > 16_777_216:
                    raise ValueError("expected two spatial dimensions with at most 16777216 cells")
                valid = np.flatnonzero(np.isfinite(y.values) & np.isfinite(x.values))
                tree = cKDTree(_xyz(y.values.flat[valid], x.values.flat[valid]))
                self._index = tree, valid, y.dims, y.shape
            tree, valid, dims, shape = self._index
            if k > tree.n:
                raise ValueError("too few valid grid cells")
            chord, local = tree.query(_xyz(lat, lon), k=list(range(1, k + 1)))
            index = valid[local]
        distance = 12742.0176 * np.arcsin(np.minimum(chord / 2, 1))
        if max_distance_km is not None and np.any(distance[:, 0] > max_distance_km):
            raise ValueError("a site is outside the distance limit")
        dims_out = ("site", "neighbor")
        ix = {d: xr.DataArray(i, dims=dims_out)
              for d, i in zip(dims, np.unravel_index(index, shape), strict=True)}
        nearest = ds.isel(ix).assign_coords(
            site=list(ids), neighbor=np.arange(1, k + 1), distance_km=(dims_out, distance),
            requested_latitude=("site", lat), requested_longitude=("site", lon))
        if method == "nearest":
            if max_distance_km is not None and np.any(distance > max_distance_km):
                raise ValueError("a neighbor is outside the distance limit")
            return nearest.isel(neighbor=0, drop=True) if k == 1 else nearest
        dist = nearest.distance_km
        allowed = dist <= max_distance_km if max_distance_km is not None else True
        values = {}
        for name, var in nearest.data_vars.items():
            if "neighbor" not in var.dims:
                values[name] = var
                continue
            if var.attrs.get("standard_name") == "wind_from_direction":
                raise ValueError("interpolate wind components before deriving direction")
            usable = np.isfinite(var) & allowed
            exact = usable & (dist <= 1e-8)
            w = xr.where(exact.any("neighbor"), exact, usable / dist.clip(min=1e-8)**power)
            weight = w.sum("neighbor")
            result = (var.where(usable, 0) * w).sum("neighbor") / weight.where(weight > 0)
            values[name] = result.assign_attrs(var.attrs)
        return xr.Dataset(values, attrs=ds.attrs).assign_coords(
            site=list(ids), latitude=("site", lat), longitude=("site", lon),
            nearest_distance_km=("site", distance[:, 0]))

    def plot(self, variable, *, ax=None, preset=None, **options):
        """Plot a native or geographic field, optionally using a unit-aware plot_presets() scale."""
        data = self._ds[variable]
        if data.ndim != 2:
            raise ValueError("select one two-dimensional field")
        if preset is not None:
            from .plotting import style
            data = style(data, preset, options)
        if ax is not None and hasattr(ax, "projection") and "transform" not in options:
            options["transform"] = self.cartopy_crs
        if self.crs is None:
            return data.plot.pcolormesh(x="longitude", y="latitude", ax=ax, **options)
        return data.plot.pcolormesh(x="x", y="y", ax=ax, **options)
