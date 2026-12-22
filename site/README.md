# Website and grid catalog

The [public site](https://oxinwp.pages.dev/) runs on Cloudflare Pages. The static build uses Python 3.11 or newer and the local CLI. It needs no provider credentials, JavaScript package manager or connection to a forecast server.

From the repository root, choose a new or empty output directory.

```sh
cargo build --locked -p oxinwp
python site/build.py --cli target/debug/oxinwp --output target/site --base-url https://oxinwp.pages.dev/
python site/check.py target/site
python -m http.server 8000 --bind 127.0.0.1 --directory target/site
```

Use `target/debug/oxinwp.exe` on Windows. Visit [localhost](http://127.0.0.1:8000/) and check the rotating globe and moving dot columns, reduced motion, downloads and both copyable agent prompts. Test provider search, grid filters and sorting with a mouse and keyboard. Reload the filtered URL and check the product selector on a grid page. Keep the published version in sync with the release downloads.

## Terminal installation

The landing page offers three commands. `npm i -g oxinwp` installs the [public npm package](https://www.npmjs.com/package/oxinwp), `npx oxinwp` opens help without a global install, and Cargo builds the tagged source. The **Copy** button copies only the selected command. The local preview and public site use the same registry commands.

The [Node.js launcher](npm/README.md) ships separately from the website and has no install scripts or package dependencies. On first use it downloads the matching GitHub release, verifies its SHA-256 digest and extracts the binary with the system `tar`. It checks the executable against a second pinned digest before each run. Both commands share the native binary in the user cache.

For a release, update the version in [the package manifest](npm/package.json) to match the Cargo workspace. Copy the archive digests from the release's `SHA256SUMS`, verify the archives and compute the binary digests from the extracted `oxinwp` or `oxinwp.exe`. Run the site checks. From `site/npm`, run `npm pack`, inspect the archive and test it in a clean npm prefix. After publishing the tested archive, check `npm view oxinwp@latest version dist.integrity` and try both commands in a clean environment.

## Catalog

The generator reads `oxinwp --json models` for the index, individual grid pages and `models.json`. Each example uses a date from the [recorded grid checks](../docs/grid-checks-2026-12-19.csv). The generator runs `oxinwp urls` offline for that model, product, run and lead. It omits commands that need extra selectors or a mirror. A resolved URL does not guarantee that an object is still available.

## Wind data and artwork

The globe uses the [NOAA GFS](https://registry.opendata.aws/noaa-gfs-bdp-pds/) analysis from 00 UTC on 1 January 2025. Dots follow the 0.5° land mask. The wind trails follow interpolated 250 hPa winds with time sped up. Rotation starts automatically while the globe is visible. Visitors who prefer reduced motion see a still globe.

The dotted bars in the background are decorative. They use the repeating SVG tile in `bars.svg` and share the globe’s animation clock.

The site bundles `wind.json`. To regenerate it, use an empty scratch directory under `target` for the two small GRIB selections and about 36 MB of temporary CSVs. Run these commands from the repository root with `oxinwp` on your path.

```sh
mkdir target/globe
oxinwp fetch gfs -r 2025010100 -f 0 -p pgrb2.0p50 -s ':LAND:surface:' --max-bytes 250000 -o target/globe/land.grib2
oxinwp fetch gfs -r 2025010100 -f 0 -p pgrb2.1p00 -s ':(UGRD|VGRD):250 mb:' --max-bytes 250000 -o target/globe/air.grib2
oxinwp export target/globe/land.grib2 --bbox=-180,-90,180,90 -o target/globe/land.csv
oxinwp export target/globe/air.grib2 --bbox=-180,-90,180,90 -o target/globe/air.csv
python site/globe.py target/globe/land.csv target/globe/air.csv
```

The generator encodes each row as Base64. Both grids start at 90°N, 0°E and run east, then south. The land mask uses one bit per cell, least significant bit first. The wind grids keep every second row and column from the 1° input. Each component is rounded to whole metres per second and stored with an offset of 128.

The catalog uses the repository's HRRR [banner](../assets/banner.svg). The share image is a PNG rendering of the banner. The Latin WOFF2 files come from Fontsource Barlow and Barlow Condensed 5.3.1 under the [SIL Open Font License](fonts/OFL.txt).

## Deployment

The production project uses Cloudflare Pages Direct Upload. A Git push runs tests. It does not publish a new website. After checking the output, a maintainer with Pages access can publish the generated files from a clean checkout.

```sh
wrangler pages deploy target/site --project-name oxinwp --branch main
```

Use the output directory only. Keep account configuration and credentials outside the repository.
