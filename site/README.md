# Website and grid catalog

The [public site](https://oxinwp.pages.dev/) runs on Cloudflare Pages. The static build uses Python 3.11 or newer and the local CLI. It needs no provider credentials, JavaScript package manager or connection to a forecast server.

From the repository root, choose a new or empty output directory.

```sh
cargo build --locked -p oxinwp
python site/build.py --cli target/debug/oxinwp --output target/site --base-url https://oxinwp.pages.dev/
python site/check.py target/site
python -m http.server 8000 --bind 127.0.0.1 --directory target/site
```

Use `target/debug/oxinwp.exe` on Windows. Visit [localhost](http://127.0.0.1:8000/) and check the wind controls, downloads, agent setup, search filters and product selectors. Keep the published version in sync with the release downloads.

## Catalog

The generator reads `oxinwp --json models` for the index, individual grid pages and `models.json`. Each example uses a date from the [recorded grid checks](../docs/grid-checks-2026-12-19.csv). The generator runs `oxinwp urls` offline for that model, product, run and lead. It omits commands that need extra selectors or a mirror. A resolved URL does not guarantee that an object is still available.

## Wind data and artwork

The wind display uses [NOAA GFS](https://registry.opendata.aws/noaa-gfs-bdp-pds/) at 00 UTC on 1 January 2025. To reproduce the input, sample the 1° grid from 60°N to 16°N and 140°W to 60°W, ordered west to east within each row and north to south across rows. Use a JSON array of objects with `id`, `latitude` and `longitude`.

```sh
oxinwp --json grib gfs -p pgrb2.1p00 -r 2025010100 -f 0 -s ':(UGRD|VGRD):(250|500|850) mb:' --points points.json --max-bytes 600000
```

Each layer in `wind.json` holds the eastward and northward components rounded to tenths of a metre per second. The plot interpolates between cells for display. The readout uses the selected cell. Particle speed is accelerated, and relief and brightness are scaled to each level. The animation illustrates a single analysis.

The catalog uses the repository's HRRR [banner](../assets/banner.svg). The share image is a PNG rendering of the banner. The Latin WOFF2 files come from Fontsource Barlow and Barlow Condensed 5.3.1 under the [SIL Open Font License](fonts/OFL.txt).

## Deployment

The production project uses Cloudflare Pages Direct Upload. A Git push runs tests. It does not publish a new website. After checking the output, a maintainer with Pages access can publish the generated files from a clean checkout.

```sh
wrangler pages deploy target/site --project-name oxinwp --branch main
```

Use the output directory only. Keep account configuration and credentials outside the repository.
