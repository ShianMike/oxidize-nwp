"""Offline checks for an installed wheel."""
import unittest
from pathlib import Path
from importlib.util import find_spec
from unittest.mock import patch

import oxidize_nwp as nwp


class Bindings(unittest.TestCase):
    def test_zarr_points_require_unique_valid_sites(self):
        client = nwp.Client()
        for sites in ([], [("x", 0, 0), ("x", 0, 0)], [("x", 91, 0)], [("", 0, 0)]):
            with self.subTest(sites=sites), self.assertRaises(ValueError):
                client.zarr_points("arco-era5", "2m_temperature", sites, run="2025010100")

    def test_zarr_batch_distinguishes_analysis_and_forecast_hours(self):
        c = nwp.Client()
        sites = [("A", 31., 90.)]
        with patch.object(nwp.Client, "zarr_points", return_value={}) as read:
            rows = list(c.batch("arco-era5", "2025010100", None, operation="zarr_points",
                                field="t2m", locations=sites))
            self.assertEqual(rows, [("2025010100", None, {})])
            read.assert_called_once_with("arco-era5", run="2025010100", hour=None,
                                         field="t2m", locations=sites)
        with patch.object(nwp.Client, "zarr", return_value={}) as read:
            list(c.batch("arco-era5-fc", "2025010106", 0, operation="zarr", field="tp"))
            read.assert_called_once_with("arco-era5-fc", run="2025010106", hour=0, field="tp")

    def test_zarr_stores_and_metadata_budget(self):
        self.assertEqual(set(nwp.ARCO_STORES), {
            "arco-era5", "arco-era5-ml", "arco-era5-sfc",
            "arco-era5-fc", "arco-era5-moisture",
        })
        with self.assertRaises(ValueError):
            nwp.Client().zarr_metadata("arco-era5", max_bytes=0)

    def test_pacific_run_fields_and_depths(self):
        here = nwp.models(21.3, -157.9)["grids"]
        for grid in ("wrf-oahu", "ncep-pac", "roms-oahu", "ww3-hawaii", "swan-oahu"):
            self.assertIn(grid, here)
        url = nwp.urls("roms-hi", "2025010100", 3, product="temp", level="0.25")[0]["url"]
        self.assertIn("time_start=2025-01-01T03:00:00Z", url)
        self.assertIn("&vertCoord=0.25&", url)
        with self.assertRaises(ValueError):
            nwp.urls("roms-waikiki", "2025010100", product="salt", level="5000")

    def test_access_product_defaults_follow_member_selection(self):
        path = nwp.urls("access-ge", "2023010106", member="34")[0]["url"]
        self.assertIn("/0600/pf/034/sfc/", path)
        with self.assertRaisesRegex(ValueError, "control accepts only member 0"):
            nwp.urls("access-ge", "2023010106", product="control", member="34")
        with self.assertRaisesRegex(ValueError, "no shared AUSWAVE grid"):
            nwp.Client().netcdf("auswave-g", "2024120900", "hs",
                                [("outside", 40, 15)], select=["time=0"])

    def test_archived_members_and_nowcasts(self):
        budapest = nwp.models(47.5, 19.04)["grids"]
        for name in ("wrf-hu", "arome-hu", "meander", "chimere-hu", "focus-hu"):
            self.assertIn(name, budapest)
        self.assertNotIn("inca-si", budapest)
        self.assertIn("inca-si", nwp.models(46.05, 14.51)["grids"])
        lead = nwp.urls("aladin-si", "2026122100", 72)[0]
        self.assertEqual(lead["zip_member"], {"indexed": "nwp_2026122100_0072.grb"})
        with self.assertRaises(ValueError):
            nwp.urls("focus-hu", "2026122100", 38)

    def test_nearshore_grids_and_nordic_archives(self):
        for lon in (-66.10, 293.90):
            hits = nwp.models(18.47, lon)
            self.assertEqual(hits["nwps_products"], ["sju-cg2", "sju-cg1", "sju-cg0"])
        self.assertIn("nora3-atmos", nwp.models(59.91, 10.75)["grids"])
        self.assertNotIn("nwps", nwp.models(59.91, 10.75)["grids"])
        grid = nwp.urls("nwps", "2026122012", product="sju-cg2")[0]["url"]
        self.assertTrue(grid.endswith("/sju/12/CG2/nwps.t12z.cg2.sju.grib2"))
        wind = nwp.urls("nora10", "2010010100", product="windspeed_080m")[0]["url"]
        self.assertTrue(wind.endswith("/windinlevels/080m/windspeed_080m_201001.nc"))
        with self.assertRaisesRegex(ValueError, "no shared NWPS"):
            nwp.Client().point("nwps", "2026122012", 1, 43, -100)
        with self.assertRaises(ValueError):
            nwp.urls("nora3-atmos", "2025010200")
        with self.assertRaises(ValueError):
            nwp.urls("nora3", "2025010100", 5, "sfx")

    def test_digital_forecast_validation(self):
        client = nwp.Client()
        for invalid in (
            {"message": 0}, {"message": 129}, {"max_bytes": 0},
            {"valid": "2025010100", "message": 1},
            {"run": "202501010047", "as_of": "2025010101"},
            {"product": "oceanic", "variable": "temp"},
            {"locations": []}, {"locations": [("bad", 95, 20)]},
            {"product": "auto"}, {"product": "auto", "locations": [("MNL", 14.6, 120.98)]},
        ):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                client.ndfd(**invalid)

    def test_exact_valid_time_and_stations(self):
        self.assertEqual(nwp.run_for("gfs", "2025010100", 6), "2024123118")
        self.assertEqual(nwp.run_for("glmp-subh", "2025010100"), "202412312345")
        with self.assertRaises(ValueError):
            nwp.run_for("gfs", "2025010100", 3)
        with self.assertRaises(ValueError):
            nwp.Client().nexrad("../x", "2025010100")

    def test_bounded_batch_and_errors(self):
        class Client(nwp.Client):
            def probe(self, model, run, *, hour=0):
                if hour == 3:
                    raise OSError("not published")
                return model, run, hour

        c = Client()
        runs = ["2025010100", "2025010106"]
        rows = list(c.batch("gfs", iter(runs), [0, 3, 6], operation="probe", errors="return"))
        self.assertEqual([(r, h) for r, h, _ in rows], [(r, h) for r in runs for h in [0, 3, 6]])
        self.assertIsInstance(rows[1][2], OSError)
        self.assertEqual([h for _, h, _ in c.missing("gfs", runs, [0, 3])], [3, 3])
        self.assertEqual(c.wait_for("gfs", runs[0]), ("gfs", runs[0], 0))
        with patch("time.sleep") as pause, self.assertRaises(TimeoutError):
            c.wait_for("gfs", runs[0], hour=3, polls=2, interval=7)
        pause.assert_called_once_with(7)
        with self.assertRaises(OSError):
            list(c.batch("gfs", runs, [3], operation="probe"))
        for options in ({"workers": 33}, {"operation": "fetch", "path": "same.grib"}):
            with self.assertRaises(ValueError):
                list(c.batch("gfs", runs, [3, 6], **options))

    def test_regional_coverage_and_paths(self):
        self.assertIn("fmi-harmonie", nwp.models(60.17, 24.94)["grids"])
        stream = nwp.urls("fmi-wam", "2026122000", 6, region="23_58_26_60")[0]
        self.assertTrue(stream["generated"] and stream["single_message"])
        self.assertTrue(stream["url"].endswith("bbox=23,58,26,60"))
        with self.assertRaises(ValueError):
            nwp.urls("fmi-wam", "2026122000", 5)
        self.assertIn("hrrr-ak", nwp.models(61.2181, -149.9003)["grids"])
        self.assertIn("wrf-ar", nwp.models(-34.6, -58.38)["grids"])
        self.assertTrue({"cosmo-pl", "alaro-pl", "arome-pl"}.issubset(nwp.models(52.23, 21.012)["grids"]))
        daily = nwp.urls("wrf-ar", "2026121900", 24, "24H")[0]
        self.assertTrue(daily["url"].endswith("WRFDETAR_24H_20261219_00_001.nc"))
        with self.assertRaises(ValueError):
            nwp.urls("cosmo-pl", "2026121900", 1, "00c")

    def test_subhourly_runs_and_sparse_options(self):
        src = nwp.urls("glmp-subh", "202612190045", 0, "30")[0]
        self.assertIn("glmp.t0045z.subh.f0030", src["url"])
        with self.assertRaises(ValueError):
            nwp.urls("glmp-subh", "202612190010", 0, "30")
        client = nwp.Client()
        with self.assertRaises(ValueError):
            client.point("msm", "2026121800", 1, 35, 140, sparse=True, subfield=0)
        with self.assertRaises(ValueError):
            client.point("msm", "2026121800", 1, 35, 140, subfield=2)

    def test_tiles_ensembles_and_limits(self):
        entry = nwp.urls("ukmo-wis", "2026121900", 3, region="asia")[0]
        self.assertIn(".70_0_-170_90.", entry["url"])
        member = nwp.urls("eagle-ens", "2026121600", 6, member="30")[0]
        self.assertIn("/mem030/", member["url"])
        client = nwp.Client()
        with self.assertRaises(ValueError):
            client.point("eagle-ens", "2026121600", 1, 14, 120, member="31")
        with self.assertRaises(ValueError):
            client.latest("eagle-ens", attempts=0)
        with self.assertRaises(ValueError):
            client.point("ukmo-wis", "2026121900", 1, 14, 120, region="unknown")

    def test_regional_products(self):
        client = nwp.Client()
        url = nwp.urls("meps-member", "2026121801", 6, "pl", member="3", level="2")[0]["url"]
        self.assertIn("member_03/meps_pl_06", url)
        with self.assertRaises(ValueError):
            nwp.urls("meps-member", "2026121801", member="0")
        with self.assertRaises(ValueError):
            client.discover("metno", "../other")
        with self.assertRaises(ValueError):
            client.netcdf("gfs", "2025010100", "t", [("x", 30, 40)])
        with self.assertRaises(ValueError):
            client.netcdf("wrf-galicia", "2026121800", "temp", [("x", 30, 40)], select=["time=-1"])

    def test_crop_rejects_invalid_requests_before_io(self):
        with self.assertRaisesRegex(ValueError, "west,south,east,north"):
            nwp.crop("missing.grib2", (0, 50, 40, -50), "out.grib2")
        with self.assertRaisesRegex(ValueError, "pattern"):
            nwp.Client().crop("gfs", "2025010100", True, (0, 0, 1, 1), "out.grib2")
        with self.assertRaisesRegex(ValueError, "multiple tiles"):
            nwp.Client().crop("ukmo-wis", "2025010100", 1, (-52, 1, -48, 2), "out.grib2")

    def test_arl_archive_and_forecast_selection(self):
        url = nwp.urls("gdas-arl", "2024022900")[0]["url"]
        self.assertTrue(url.endswith("/gdas1/2024/gdas1.feb24.w5"))
        client = nwp.Client()
        with self.assertRaisesRegex(ValueError, "ARL sources"):
            client.arl("gfs", "2025010100")
        with self.assertRaisesRegex(ValueError, "slot"):
            client.arl("ngm", "1995010100", slot=1, time="1995010100")
        with self.assertRaisesRegex(ValueError, "forecast lead"):
            client.arl("gefs-ready", "2026121900", hour=87, slot=0)
        with self.assertRaisesRegex(ValueError, "member"):
            client.arl("refs-ready", "2026121900", member=6)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            client.arl("gdas-arl", "2025010100", fields=["temp", "TEMP"], cells=[(0, 0)])
        with self.assertRaisesRegex(ValueError, "too many"):
            client.arl("gdas-arl", "2025010100", fields=["TEMP"], levels=list(range(257)))

    def test_snow4_validation(self):
        client = nwp.Client()
        with self.assertRaisesRegex(ValueError, "outside"):
            client.snow4("2026122012", [("remote", 0, 0)])
        with self.assertRaisesRegex(ValueError, "invalid"):
            client.snow4("2026122000", [("origin", 51, 9)], product="gdn")

    def test_station_guidance(self):
        client = nwp.Client()
        self.assertIn("mosmix-l", nwp.MOS_MODELS)
        self.assertIn("swsmos", nwp.MOS_MODELS)
        self.assertEqual(len(set(nwp.MOS_MODELS)), 15)
        with self.assertRaisesRegex(ValueError, "coordinates"):
            client.stations(road=True, near=(91, 0))
        with self.assertRaisesRegex(ValueError, "ICAO"):
            client.mos("swsmos", icao="EDDF")
        self.assertIn("dmo-icon", nwp.MOS_MODELS)
        with self.assertRaisesRegex(ValueError, "coordinates"):
            client.stations(near=(91, 0))
        with self.assertRaisesRegex(ValueError, "archived"):
            client.mos("avn", "KDSM")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            client.mos("mosmix-s", "98429,98429")
        with self.assertRaisesRegex(ValueError, "station"):
            client.mos("gfs", "KDSM", near=(42, -93))
        with self.assertRaisesRegex(ValueError, "issue hour"):
            client.mos("mosmix-l", "98429", run="2026122000")
        with self.assertRaisesRegex(ValueError, "inventory"):
            client.mos("nbs", "KDSM", fields=["tmp"], inventory=True)
        with self.assertRaisesRegex(ValueError, "distance"):
            client.mos("mosmix-l", near=(14.6, 121), max_distance_km=-1)

    def test_gdex_and_station_selection(self):
        client = nwp.Client()
        with self.assertRaises(ValueError):
            nwp.Client().bufkit("gfs", "2025010100", "KORD", hour=0, hours=[0])
        self.assertIn("sref", nwp.BUFKIT_MODELS)
        self.assertEqual(len(set(nwp.BUFKIT_MODELS)), 8)
        url = nwp.urls("cfsr", "2000022900")[0]["url"]
        self.assertTrue(url.endswith("pgbhnl.gdas.20000226-20000229.tar"))
        with self.assertRaisesRegex(ValueError, "budget"):
            client.archive("cfsr", "2009010100", max_bytes=511)
        with self.assertRaisesRegex(ValueError, "message"):
            client.archive("cfsr", "2009010100", locations=[("a", 41, -90)])
        with self.assertRaisesRegex(ValueError, "offset"):
            client.archive("cfsr", "2009010100", offset=1, message=1)
        with self.assertRaisesRegex(ValueError, "cycle"):
            client.bufkit("sref", "2014030300", "KORD", member=0)
        with self.assertRaisesRegex(ValueError, "station"):
            client.bufkit("gfs", "2025010100", "../private")
        with self.assertRaisesRegex(ValueError, "inventory"):
            client.bufkit("hrrr", "2025010100", "KORD", inventory=True, hour=0)
        for invalid in (-1, 128, True, ""):
            with self.assertRaisesRegex(ValueError, "member"):
                client.bufkit("sref", "2014030303", "KORD", member=invalid)

    def test_catalog(self):
        example = Path(__file__).resolve().parents[1] / "examples" / "models.json"
        self.assertEqual(nwp.load_catalog(example), 1)
        urls = nwp.urls("demo-global", "2025010100", 3)
        self.assertEqual(len(urls), 2)
        self.assertTrue(urls[0]["url"].endswith("pgrb2.0p25.f003"))
        self.assertIn("demo-gfs", nwp.models(14.6, 120.98)["grids"])
        with self.assertRaises(ValueError):
            nwp.load_catalog(example)

    def test_targets(self):
        self.assertIn("hrrr", nwp.models(35.2, -97.4)["grids"])
        self.assertNotIn("hrrr", nwp.models(14.6, 120.98)["grids"])
        self.assertTrue(nwp.urls("gfs", "2025010100", 3)[0]["url"].endswith("f003"))
        with self.assertRaises(ValueError):
            nwp.urls("gfs", "bad")
        with self.assertRaises(ValueError):
            nwp.Client(jobs=0)

    def test_local_station_series(self):
        from tempfile import TemporaryDirectory
        text = "SNPARM = PRES;TMPC\nSTNPRM = SHOW\n"
        for hour in [0, 3]:
            text += (f"STID = KORD STNM = 725300 TIME = 250101/{hour:02}00\n"
                     f"SLAT = 42 SLON = -88 SELV = 196\nSTIM = {hour}\nSHOW = 1\n"
                     "PRES TMPC\n950 10\n850 -2\n")
        with TemporaryDirectory() as folder:
            path = Path(folder) / "station.buf"
            path.write_text(text, encoding="ascii")
            self.assertEqual(nwp.bufkit_file(path, inventory=True)["inventory"][0]["hours"], [0, 3])
            group = nwp.bufkit_file(path, hours=[])
            self.assertEqual(group["transfer"]["requests"], 0)
            self.assertEqual(group["profiles"][1], nwp.bufkit_file(path, hour=3)["profile"])
            self.assertEqual(group["profiles"][1]["station"], "KORD")
            self.assertEqual(group["profiles"][1]["member_index"], 0)
            with self.assertRaises(ValueError):
                nwp.bufkit_file(path, hours=[0, 6])
            with self.assertRaises(ValueError):
                nwp.bufkit_file(path, max_bytes=10)

    def test_seasonal_stores(self):
        self.assertIn("ifs-46-reforecast-ocean", nwp.SEASONAL_STORES)
        self.assertEqual(len(set(nwp.SEASONAL_STORES)), 9)
        with self.assertRaises(ValueError):
            nwp.Client().seasonal_runs("seas5", "t2m", max_bytes=0)
        with self.assertRaises(ValueError):
            nwp.Client().seasonal_runs("arco-era5", "t2m")

    def test_column(self):
        levels = [
            dict(pressure_hpa=850, height_gpm=1500, u_ms=2, v_ms=3,
                 temperature_c=20, relative_humidity_percent=50),
            dict(pressure_hpa=500, height_gpm=5500, u_ms=5, v_ms=7),
        ]
        result = nwp.analyze(levels, pressures=[850, 700], shear=(850, 500))
        self.assertEqual(result["bulk_shear"]["magnitude_ms"], 5)
        self.assertIsNone(result["levels"][1]["temperature_c"])
        self.assertAlmostEqual(result["levels"][0]["diagnostics"]["dewpoint_c"], 9.27, places=1)
        self.assertIsNone(result["k_index_c"])
        self.assertAlmostEqual(result["levels"][0]["diagnostics"]["vapor_pressure_deficit_hpa"], 11.685, places=2)
        saturated = [dict(pressure_hpa=p, temperature_c=t, relative_humidity_percent=100)
                     for p, t in [(850, 20), (700, 10), (500, -10)]]
        self.assertAlmostEqual(nwp.analyze(saturated, pressures=[750])["k_index_c"], 50)
        mid = nwp.analyze(levels, heights=[3500])["levels"][0]
        self.assertAlmostEqual(mid["pressure_hpa"], (850 * 500)**0.5)
        with self.assertRaises(ValueError):
            nwp.analyze(levels, pressures=[1000])

    def test_native_parameters_and_message_selection(self):
        path = nwp.urls("aladin", "2026121800", product="pressure",
                        variable="TEMPERATUR", level="1000")[0]["url"]
        self.assertTrue(path.endswith("_P00000TEMPERATUR.grb.bz2"))
        with self.assertRaises(ValueError):
            nwp.urls("aladin", "2026121800", product="pressure", level="987")
        client = nwp.Client()
        for bad in (0, 129, True):
            with self.assertRaises(ValueError):
                client.point("aladin", "2026121800", bad, 50, 14)
        with self.assertRaises(ValueError):
            client.geosphere(variables=["2t"])
        with self.assertRaises(ValueError):
            client.geosphere("nwp-v2-1h-1km", locations=[("site", 91, 13)])


@unittest.skipUnless(all(find_spec(p) for p in ("numpy", "xarray", "pyproj", "scipy")),
                     "optional scientific dependencies")
class LabeledArrays(unittest.TestCase):
    @staticmethod
    def section_profiles():
        levels = [dict(pressure_hpa=p, height_gpm=h, temperature_c=t, relative_humidity_percent=60)
                  for p, h, t in [(950, 500, 20), (850, 1500, 15), (700, 3000, 0), (500, 5500, -10)]]
        return [dict(latitude=40, longitude=-77, reference_time="2025-01-01T00:00:00Z",
                     valid_time=f"2025-01-01T0{h}:00:00Z", levels=[x.copy() for x in levels])
                for h in (6, 0, 3)]

    def test_time_height_masks_and_order(self):
        import numpy as np
        profiles = self.section_profiles()
        profiles[1]["levels"][1]["height_gpm"] = None
        ds = nwp.time_height(profiles, heights=[200, 500, 1000, 1500, 3000, 6000])
        self.assertTrue(np.isnat(ds.time).sum().item() == 0)
        self.assertEqual(ds.time.dt.hour.values.tolist(), [0, 3, 6])
        self.assertTrue(ds.temperature_c.isel(height_gpm=[0, 5]).isnull().all())
        self.assertTrue(ds.temperature_c.isel(time=0, height_gpm=[2, 3]).isnull().all())
        self.assertAlmostEqual(ds.temperature_c[1, 2].item(), 17.5)
        self.assertTrue(np.isfinite(ds.k_index_c).all())
        ds = nwp.time_height(profiles, pressures=[1000, 850, 700])
        self.assertTrue(ds.temperature_c.isel(pressure_hpa=0).isnull().all())
        self.assertEqual(ds.vapor_pressure_deficit_hpa.attrs["units"], "hPa")
        for bad in [[], profiles[:1] * 2, profiles[:1] + [dict(profiles[1], longitude=0)],
                    profiles[:1] + [dict(profiles[1], member_index=1)]]:
            with self.assertRaises(ValueError):
                nwp.time_height(bad, pressures=[850])
        for invalid in [{}, {"pressures": [100, 100]}, {"heights": [1], "pressures": [850]}]:
            with self.assertRaises(ValueError):
                nwp.time_height(profiles, **invalid)

    @unittest.skipUnless(find_spec("matplotlib"), "optional plotting package")
    def test_plot_time_height(self):
        from matplotlib import pyplot as plt
        for query in [{"heights": [1000, 1500, 2000]}, {"pressures": [850, 700, 500]}]:
            ds = nwp.time_height(self.section_profiles(), **query)
            mesh = nwp.plot_time_height(ds)
            self.assertEqual(mesh.axes.yaxis_inverted(), "pressures" in query)
            mesh.figure.canvas.draw()
            plt.close(mesh.figure)

    @staticmethod
    def grid(hour=0):
        import numpy as np
        from oxidize_nwp.arrays import dataset
        fields, blocks = [], []
        for i, (key, data) in enumerate([("UGRD", [3, 0, 0, 2, 4, np.nan]),
                                         ("VGRD", [4, 0, 2, 2, 4, 6])], 1):
            meta = dict(variable=key, description=key, width=3, height=2, field=i,
                        level=10, reference_time="2025-01-01T00:00:00Z",
                        valid_time=f"2025-01-01T{hour:02}:00:00Z")
            fields.append(dict(metadata=meta, units="m s-1", grid_relative=False))
            blocks.append(np.asarray(data, dtype="f4").tobytes())
        return dataset((dict(fields=fields, x=[179, 180, 181], y=[1, 0], mapping=None), blocks))

    def test_wind_and_dateline(self):
        import numpy as np
        ds = self.grid()
        self.assertEqual(ds.oxinwp.center, (0., 180.))
        self.assertEqual(ds.oxinwp.crop(180, 0, -179, 1).sizes["x"], 2)
        self.assertEqual(ds.oxinwp.longitudes().longitude.values.tolist(), [179, -180, -179])
        ring = ds.oxinwp.boundary()
        np.testing.assert_array_equal(ring[0], ring[-1])
        wind = ds.oxinwp.with_wind()
        self.assertEqual(wind.wind_speed.values[0, 0], 5)
        self.assertTrue(np.isnan(wind.wind_direction.values[0, 1]))
        self.assertAlmostEqual(wind.wind_direction.values[0, 2], 180)
        ds.VGRD.attrs["level"] = 100
        with self.assertRaises(ValueError):
            ds.oxinwp.with_wind()

    def test_spherical_search_and_missing_values(self):
        import numpy as np
        ds = self.grid()
        near = ds.oxinwp.pick_points([("west", 0, -180)], k=3)
        self.assertEqual(near.UGRD.values[0, 0], 4)
        self.assertEqual(near.distance_km.values[0, 0], 0)
        interp = ds.oxinwp.pick_points([("a", 0, 179.5), ("b", 0, -179.5), ("c", 1, 179)],
                                       method="idw", k=2)
        np.testing.assert_allclose(interp.UGRD, [3., 4., 3.])
        with self.assertRaises(ValueError):
            ds.oxinwp.pick_points([("far", 87, 10)], max_distance_km=25)
        with self.assertRaises(ValueError):
            ds.oxinwp.pick_points([("same", 0, 0), ("same", 1, 1)])

    def test_neighbors_match_independent_tree(self):
        import numpy as np
        from scipy.spatial import cKDTree
        from oxidize_nwp.arrays import _regular_neighbors, _xyz
        rng = np.random.default_rng(12)
        x, y = rng.permutation(np.arange(360)), np.arange(89, -90, -1)
        lat, lon = rng.uniform(-90, 90, 37), rng.uniform(-180, 360, 37)
        yy, xx = np.broadcast_arrays(y[:, None], x)
        tree = cKDTree(_xyz(yy.ravel(), xx.ravel()))
        for k in (1, 4, 17):
            dist, idx = _regular_neighbors(y, x, lat, lon, k)
            reference, cells = tree.query(_xyz(lat, lon), k=list(range(1, k + 1)))
            np.testing.assert_allclose(dist, reference, atol=1e-12)
            np.testing.assert_array_equal(idx, cells)

    def test_series_and_frame(self):
        class Client(nwp.Client):
            def xarray(self, model, run, *, hour, pattern):
                ds = LabeledArrays.grid(hour)
                ds.attrs["source"] = model
                return ds if hour != 9 else ds.assign_coords(longitude=[0, 1, 2])

            def inventory(self, model, run):
                return nwp_test_inventory

        nwp_test_inventory = [dict(variable="TMP", level="surface", offset=0,
                                   length=65, description="test")]
        c = Client()
        self.assertEqual(c.inventory_frame("gfs", "2025010100").offset.item(), 0)
        ds = c.series("gfs", "2025010100", [0, 3, 6], "wind")
        self.assertEqual(ds.UGRD.shape, (3, 2, 3))
        self.assertEqual(ds.valid_time.dt.hour.values.tolist(), [0, 3, 6])
        self.assertNotIn("valid_time", ds.UGRD.attrs)
        with self.assertRaisesRegex(ValueError, "different grids"):
            c.series("gfs", "2025010100", [0, 9], "wind")
        with self.assertRaisesRegex(ValueError, "max_total_cells"):
            c.series("gfs", "2025010100", [0, 3], "wind", max_total_cells=15)

    @unittest.skipUnless(find_spec("cartopy"), "optional mapping package")
    def test_cartopy_projections_and_map_axes(self):
        import cartopy.crs as ccrs
        import matplotlib.pyplot as plt
        import numpy as np
        import xarray as xr
        from oxidize_nwp.arrays import _coordinates

        grid = self.grid()
        self.assertIsInstance(grid.oxinwp.cartopy_crs, ccrs.PlateCarree)
        x, y = [0, 3000, 6000], [0, 3000]
        for mapping in (
            dict(grid_mapping_name="lambert_conformal_conic", standard_parallel=[38.5, 38.5],
                 latitude_of_projection_origin=38.5, longitude_of_central_meridian=-97.5),
            dict(grid_mapping_name="polar_stereographic", standard_parallel=-60,
                 latitude_of_projection_origin=-90, straight_vertical_longitude_from_pole=100),
        ):
            mapping.update(earth_radius=6371229., false_easting=100000., false_northing=200000.)
            coords = _coordinates(dict(mapping=mapping, x=x, y=y))
            ds = xr.Dataset({"UGRD": (("y", "x"), grid.UGRD.values)}, coords=coords)
            ds.UGRD.attrs["units"] = "m s-1"
            crs = ds.oxinwp.cartopy_crs
            xi, yi = np.meshgrid(x, y)
            pos = crs.transform_points(ccrs.PlateCarree(), ds.longitude.values, ds.latitude.values)
            np.testing.assert_allclose(pos[..., 0], xi, atol=1e-5)
            np.testing.assert_allclose(pos[..., 1], yi, atol=1e-5)
            fig, ax = plt.subplots(subplot_kw={"projection": ccrs.PlateCarree()})
            try:
                mesh = ds.oxinwp.plot("UGRD", ax=ax, preset="wind_speed", add_colorbar=False)
                fig.canvas.draw()
                self.assertIs(mesh.axes, ax)
                west, east, south, north = ax.get_extent()
                self.assertLess(west, ds.longitude.min().item())
                self.assertGreater(east, ds.longitude.max().item())
                self.assertLess(south, ds.latitude.min().item())
                self.assertGreater(north, ds.latitude.max().item())
            finally:
                plt.close(fig)

    @unittest.skipUnless(find_spec("matplotlib"), "optional plotting package")
    def test_presets_convert_without_mutation(self):
        import matplotlib.pyplot as plt
        import numpy as np
        grid = self.grid()
        grid["t"] = (grid.UGRD + 273.15).assign_attrs(units="K")
        original = grid.copy(deep=True)
        with self.assertRaises(ValueError):
            grid.oxinwp.plot("t", preset="wind_speed")
        with self.assertRaises(ValueError):
            grid.oxinwp.plot("t", preset="unknown")
        self.assertEqual(nwp.plot_presets()["snow_depth"], "cm")
        for preset, unit in nwp.plot_presets().items():
            grid["field"] = grid.UGRD.assign_attrs(units=unit)
            mesh = grid.oxinwp.plot("field", preset=preset, add_colorbar=False)
            plt.close(mesh.figure)
        mesh = grid.oxinwp.plot("t", preset="temperature", cmap="viridis", vmin=-3, vmax=4)
        try:
            mesh.figure.canvas.draw()
            self.assertEqual(mesh.get_clim(), (-3, 4))
            self.assertEqual(mesh.colorbar.ax.get_ylabel(), "Temperature [°C]")
            np.testing.assert_allclose(np.asarray(mesh.get_array()).ravel(),
                                       grid.UGRD.values.ravel(), atol=.0001)
            self.assertTrue(grid.t.identical(original.t))
        finally:
            plt.close(mesh.figure)
        mesh = grid.oxinwp.plot("t", preset="temperature_anomaly", add_colorbar=False)
        np.testing.assert_allclose(np.asarray(mesh.get_array()).ravel(), grid.t.values.ravel())
        plt.close(mesh.figure)

    @unittest.skipUnless(find_spec("matplotlib"), "optional plotting package")
    def test_plot(self):
        import matplotlib.pyplot as plt
        plot = self.grid().oxinwp.plot("UGRD")
        self.assertIsNotNone(plot.axes)
        plt.close(plot.figure)


if __name__ == "__main__":
    unittest.main()
