"""Convert the supplied Quiet Battery mouse/keyboard contours to data assets.

Usage: python scripts/import-peripheral-icons.py path/to/src/glyph_art.rs
Only artwork coordinates are imported; the renderer is local to BatteryHub.
"""
import argparse
from pathlib import Path
import re
import struct

parser = argparse.ArgumentParser()
parser.add_argument('artwork', type=Path)
args = parser.parse_args()
text = args.artwork.read_text(encoding='utf-8')
destination = Path(__file__).resolve().parents[1] / 'assets/peripheral-icons'
destination.mkdir(parents=True, exist_ok=True)

for name in ('MOUSE', 'KEYBOARD'):
    match = re.search(rf'const {name}: Artwork = Artwork \{{(.*?)\n\}};', text, re.S)
    if not match:
        raise SystemExit(f'Missing artwork: {name}')
    ratio = float(re.search(r'width:\s*([\d.]+)', match[1])[1])
    edges = []
    for contour in re.findall(r'&\[\s*((?:\([\d.,\s]+\),?\s*)+)\]', match[1]):
        points = [(float(x), float(y)) for x, y in re.findall(r'\(([\d.]+),\s*([\d.]+)\)', contour)]
        if len(points) < 3:
            raise SystemExit(f'Incomplete contour: {name}')
        edges.extend((*a, *b) for a, b in zip(points, points[1:] + points[:1]))
    if not edges:
        raise SystemExit(f'No contours: {name}')
    path = destination / f'{name.lower()}.edges'
    with path.open('wb') as output:
        output.write(struct.pack('<4sfI', b'QBGP', ratio, len(edges)))
        for edge in edges:
            output.write(struct.pack('<4f', *edge))
    print(f'{name}: width/height={ratio}, edges={len(edges)}, bytes={path.stat().st_size}')
