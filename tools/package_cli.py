"""Package a native release build of oxinwp. Run after cargo build --release -p oxinwp --all-features."""
import argparse
import json
from pathlib import Path
import platform
import subprocess
import tarfile
import zipfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("dist"))
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"], cwd=root))
    versions = {p["version"] for p in metadata["packages"]}
    if len(versions) != 1:
        raise SystemExit("Workspace package versions disagree")
    version = versions.pop()
    system = {"Windows": "windows", "Darwin": "macos", "Linux": "linux"}[platform.system()]
    arch = {"amd64": "x86_64", "x86_64": "x86_64", "arm64": "aarch64",
            "aarch64": "aarch64"}[platform.machine().lower()]
    binary = "oxinwp.exe" if system == "windows" else "oxinwp"
    exe = Path(metadata["target_directory"]) / "release" / binary
    actual = subprocess.check_output([exe, "--version"], text=True).strip()
    if actual != f"oxinwp {version}":
        raise SystemExit(f"Expected oxinwp {version}, found {actual}")
    subprocess.run([exe, "show", "gfs"], check=True, stdout=subprocess.DEVNULL)
    files = [(exe, binary), (root / "LICENSE", "LICENSE")]
    for name in ("assets/logo.svg", "assets/banner.svg"):
        files.append((root / name, name))
    args.output.mkdir(parents=True, exist_ok=True)
    prefix = f"oxinwp-v{version}-{system}-{arch}"
    if system == "windows":
        dest = args.output / (prefix + ".zip")
        with zipfile.ZipFile(dest, "x", compression=zipfile.ZIP_DEFLATED) as archive:
            for path, name in files:
                archive.write(path, name)
    else:
        dest = args.output / (prefix + ".tar.gz")
        with tarfile.open(dest, "x:gz", format=tarfile.PAX_FORMAT) as archive:
            for path, name in files:
                info = archive.gettarinfo(str(path), arcname=name)
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                info.mode = 0o755 if name == binary else 0o644
                with path.open("rb") as src:
                    archive.addfile(info, src)
    print(dest)


if __name__ == "__main__":
    main()
