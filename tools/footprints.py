"""Refresh the offline domain snapshot from public Open-Meteo manifests."""
import csv
import json
import re
import sys
from pathlib import Path
from urllib.request import urlopen

def group(rows):
    domains = {}
    for name, crs in sorted(rows.items()):
        if 'BBOX[' not in crs:
            if 'ICON Native Grid' not in crs:
                raise ValueError(name)
            continue
        bounds = tuple(map(float, crs.split('BBOX[')[1].split(']')[0].split(',')))
        if len(bounds) != 4:
            raise ValueError(name)
        projected = crs if 'METHOD[' in crs else ''
        domains.setdefault((bounds,projected),[]).append(name)
    return [dict(collections=names, bounds=bounds, projection=crs or None)
            for (bounds,crs),names in domains.items()]

def refresh(path):
    with open(path,encoding='utf8') as f:
        names = {row['collection']: row['layout'] for row in csv.DictReader(f)}
    result = {}
    for name,layout in sorted(names.items()):
        prefix = 'data_run' if layout == 'variable' else 'data_spatial'
        url = f'https://openmeteo.s3.amazonaws.com/{prefix}/{name}/latest.json'
        with urlopen(url,timeout=20) as response:
            result[name] = re.sub(r'\n\s*','',json.load(response)['crs_wkt'])
    return result

if __name__ == '__main__':
    data = group(refresh(sys.argv[1]))
    Path('src/om/domains.json').write_text(json.dumps(data,indent=2)+'\n',encoding='utf8')
