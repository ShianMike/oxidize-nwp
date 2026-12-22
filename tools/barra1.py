"""Regenerate the BARRA archive index from object names, without data downloads.

Run python tools/barra1.py with requests installed. The reference cycle determines
which of two revisions the client tries first. Review the JSON before replacing
src/catalog/barra1.json.
"""
import concurrent.futures
import json
import re

from barra2 import listing


def names(domain, period, level, var):
    folder = f"BARRA/BARRA_{domain}/v1/{period}/{level}/{var}/2010/01/"
    tag = "an" if period == "analysis" else "fc"
    hour = int(period == "forecast")
    stem = f"{var}-{tag}-{level}-PT{hour}H-BARRA_{domain}-"
    pattern = re.compile(re.escape(stem) + r"(v1(?:\.1)?)-20100101T0000Z(\.sub)?\.nc")
    matches = [m for filename in listing(folder, files=True)
               if (m := pattern.fullmatch(filename))]
    if len(matches) != 1:
        raise ValueError(f"expected one reference object under {folder}")
    match = matches[0]
    return var, match[1] == "v1.1", match[2] is None


def static_fields(domain):
    tag = "an" if domain == "R" else "fc"
    fields = []
    for filename in listing(f"BARRA/BARRA_{domain}/v1/static/", files=True):
        var = filename.split("-")[0]
        level = "mdl" if var in {"height_rho", "height_theta"} else "slv"
        if filename != f"{var}-{tag}-{level}-PT0H-BARRA_{domain}-v1.nc":
            raise ValueError(filename)
        fields.append(var)
    return dict(codes=fields, plain=[], v11=[])


def catalog():
    result = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        for domain in ("R", "SY", "TA", "PH", "AD"):
            products = {"static": static_fields(domain)}
            periods = ("analysis", "forecast") if domain == "R" else ("forecast",)
            for period in periods:
                base = f"BARRA/BARRA_{domain}/v1/{period}/"
                for level in listing(base):
                    variables = listing(f"{base}{level}/")
                    key = "an-" + level if period == "analysis" else level
                    table = dict(codes=[], plain=[], v11=[])
                    jobs = [pool.submit(names, domain, period, level, var) for var in variables]
                    for job in jobs:
                        code, newer, plain = job.result()
                        table["codes"].append(code)
                        if newer:
                            table["v11"].append(code)
                        if plain:
                            table["plain"].append(code)
                    products[key] = table
            result[domain] = products
    return result


if __name__ == "__main__":
    print(json.dumps(catalog(), sort_keys=True, indent=2))
