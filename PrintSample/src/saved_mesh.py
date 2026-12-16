"""Read the triangle strips saved with the active display state of a part.

DisplayLists format reference: https://github.com/XRTC5/sldprt-export
Derived from the strip reader in sldprt-export, copyright (c) 2026 XRTC5.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""

from collections import Counter
import math
from pathlib import Path
import struct


DESCRIPTORS = ((4, 8), (12, 100), (12, 100), (4, 8), (4, 8), (1, 8))
SIGNATURE = struct.pack("<3I", 4, 8, 2)
MAX_VERTICES = 2_000_000


def read_table(data, offset):
    fields = []
    for size, kind in DESCRIPTORS:
        if offset + 16 > len(data):
            return None
        width, tag, marker, count = struct.unpack_from("<4I", data, offset)
        start = offset + 16
        offset = start + count * size
        if (width, tag, marker) != (size, kind, 2) or count > MAX_VERTICES or offset > len(data):
            return None
        fields.append((start, count))
    lengths_start, strip_count = fields[0]
    positions, vertex_count = fields[1]
    if not 0 < strip_count <= vertex_count // 3 or fields[2][1] not in (0, vertex_count):
        return None
    lengths = struct.unpack_from(f"<{strip_count}I", data, lengths_start)
    if min(lengths) < 3 or sum(lengths) != vertex_count or fields[4][1] != strip_count:
        return None
    checks = struct.unpack_from(f"<{strip_count}I", data, fields[4][0])
    if any(check != 2 * length - 2 for check, length in zip(checks, lengths)):
        return None
    return offset, positions, lengths, vertex_count


def read_strips(data):
    vertices, triangles = [], []
    welded = {}
    offset = total = 0
    while (start := data.find(SIGNATURE, offset)) >= 0:
        table = read_table(data, start)
        if table is None:
            offset = start + 1
            continue
        offset, positions, lengths, count = table
        total += count
        if total > MAX_VERTICES:
            raise ValueError("內附顯示網格超過可處理的大小。")
        packed = memoryview(data)[positions:positions + 12 * count]
        indices = []
        for raw in struct.iter_unpack("<3f", packed):
            point = tuple(value * 1000 for value in raw)
            if not all(math.isfinite(value) for value in point):
                raise ValueError("內附顯示網格包含無效座標。")
            key = tuple(round(value * 1_000_000) for value in point)
            index = welded.get(key)
            if index is None:
                index = len(vertices)
                welded[key] = index
                vertices.append(point)
            indices.append(index)
        base = 0
        for length in lengths:
            for i in range(length - 2):
                a, b, c = indices[base + i:base + i + 3]
                if a != b and b != c and c != a:
                    triangles.append((a, c, b) if i % 2 else (a, b, c))
            base += length
    return vertices, triangles


def meshes_from_part(source, reference, FreeCAD):
    import Mesh
    from sw2fc.container import read_streams

    _, streams = read_streams(Path(source).read_bytes())
    data = streams.get("Contents/DisplayLists")
    if data is None:
        raise ValueError("零件沒有內附顯示網格。")
    vertices, triangles = read_strips(data)
    if not triangles:
        raise ValueError("零件沒有可讀取的內附顯示網格。")
    mesh = Mesh.Mesh(([FreeCAD.Vector(*point) for point in vertices], triangles))
    # A display stream can describe a different configuration from the CAD
    # geometry that we just read. Reject a clear mismatch in extent or placement.
    # The CAD bounding box can include control geometry outside a trimmed
    # surface. Compare the visible triangles instead of that larger envelope.
    reference_points, _ = reference.tessellate(0.12)
    def limits(points):
        axes = zip(*points)
        return tuple(value for axis in axes for value in (min(axis), max(axis)))

    if not reference_points or not all(math.isclose(a, b, abs_tol=0.5) for a, b in
                                      zip(limits(vertices), limits(reference_points))):
        raise ValueError("內附顯示網格的外接尺寸或位置與匯入零件不符。")
    if not mesh.isSolid() or mesh.hasNonManifolds() or mesh.hasSelfIntersections():
        raise ValueError("內附顯示網格有開放邊、非流形邊或自交。")
    result = []
    for component in mesh.getSeparateComponents():
        component.harmonizeNormals()
        points, faces = component.Topology
        edges = Counter((a, b) for i, j, k in faces for a, b in ((i, j), (j, k), (k, i)))
        if not faces or any(count != 1 or edges.get((b, a)) != 1 for (a, b), count in edges.items()):
            raise ValueError("內附顯示網格的邊界或面方向不一致。")
        result.append((points, faces))
    if not result:
        raise ValueError("內附顯示網格沒有可列印的實體。")
    return result
