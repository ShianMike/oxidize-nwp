# oxinwp

Search weather models, download selected forecast fields, and sample grid cells with the native [oxidize-nwp](https://github.com/ShianMike/oxidize-nwp) command-line tool.

[Search the model catalog](https://oxinwp.pages.dev/models/) · [CLI guide](https://github.com/ShianMike/oxidize-nwp#readme) · [Releases](https://github.com/ShianMike/oxidize-nwp/releases)

## Try it

Run the CLI without a global installation. The first command shows help. The second lists GFS products and cycles.

```sh
npx oxinwp
npx oxinwp show gfs
```

## Install

```sh
npm i -g oxinwp
oxinwp --version
```

Find models covering a location and inspect a forecast's source URLs. These queries work offline once the CLI is cached.

```sh
oxinwp models --lat 14.6 --lon 120.98
oxinwp --json urls gfs -r 2025010100 -f 3
```

## Sample a forecast

Read 2 m temperature near New York from a three-hour GFS forecast. This online request limits the GRIB payload to 320,000 bytes and returns JSON.

```sh
oxinwp --json grib gfs -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --lat 40.7 --lon -74 --sparse --max-bytes 320000
```

The result includes the sampled coordinates, valid time in UTC, value in kelvin, and transfer size. Use `oxinwp grib --help` to see the other selectors.

## Requirements

- Node.js 20 or newer and the system `tar` command.
- Windows x64, Linux x64, or macOS on Apple silicon. See the [source build instructions](https://github.com/ShianMike/oxidize-nwp#start-with-a-small-forecast) for other systems.

On the first run the launcher downloads the matching [GitHub release](https://github.com/ShianMike/oxidize-nwp/releases), verifies the archive's SHA-256 checksum, and extracts the executable. It verifies the executable before each run. No Rust toolchain or npm install scripts are needed.

npm and npx reuse the same executable under `oxinwp/<version>/<platform>` in your user cache. The cache root is `%LOCALAPPDATA%` on Windows, `~/Library/Caches` on macOS, and `$XDG_CACHE_HOME` or `~/.cache` on Linux. After `npm uninstall -g oxinwp`, you can remove that version's cached executable if you no longer use it.

## License

The CLI and launcher use the MIT license. Weather data remains subject to each [provider's terms](https://github.com/ShianMike/oxidize-nwp/blob/main/docs/sources.md).
