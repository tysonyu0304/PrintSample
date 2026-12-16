import argparse
import os
from pathlib import Path
import sys


def report(key, message=""):
    print(f"{key}\t{' '.join(str(message).splitlines())}", flush=True)


def write_preview(meshes, destination):
    import struct

    count = 0
    with open(destination, "wb") as output:
        for vertices, faces in meshes:
            count += len(faces)
            if count > 1_000_000:
                raise ValueError("預覽超過 100 萬個三角形；仍可使用匯出功能。")
            for face in faces:
                xyz = [component for index in face for component in vertices[index]]
                output.write(struct.pack("<9f", *xyz))
    if count == 0:
        raise ValueError("零件沒有可預覽的表面。")


def solid_meshes(shapes):
    import MeshPart

    for shape in shapes:
        solids = shape.Solids
        if not solids or len(shape.Faces) != sum(len(solid.Faces) for solid in solids):
            raise ValueError("含有開放曲面，無法從重建曲面匯出封閉的 3MF。")
        for solid in solids:
            mesh = MeshPart.meshFromShape(Shape=solid, LinearDeflection=0.05,
                                          AngularDeflection=0.12, Relative=False)
            if mesh.CountFacets == 0 or not mesh.isSolid():
                raise ValueError("重建的 3MF 網格未封閉，請檢查零件幾何。")
            yield mesh.Topology


def write_3mf(meshes, destination):
    import math
    from zipfile import ZIP_DEFLATED, ZipFile

    ns = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02"
    with ZipFile(destination, "w", compression=ZIP_DEFLATED) as archive:
        archive.writestr("[Content_Types].xml",
                         '<?xml version="1.0" encoding="UTF-8"?>'
                         '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                         '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                         '<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>'
                         '</Types>')
        archive.writestr("_rels/.rels",
                         '<?xml version="1.0" encoding="UTF-8"?>'
                         '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                         '<Relationship Id="rel0" Target="/3D/3dmodel.model" '
                         'Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>'
                         '</Relationships>')
        count = 0
        with archive.open("3D/3dmodel.model", "w") as model:
            def emit(line):
                model.write(line.encode("utf-8"))

            emit(f'<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="{ns}"><resources>\n')
            for count, (vertices, faces) in enumerate(meshes, start=1):
                origin = vertices[0]
                volume = math.fsum((vertices[a] - origin).dot(
                    (vertices[b] - origin).cross(vertices[c] - origin)) for a, b, c in faces)
                if not math.isfinite(volume) or volume == 0.0:
                    raise ValueError("重建的 3MF 網格沒有有效體積。")
                emit(f'<object id="{count}" type="model"><mesh><vertices>\n')
                for point in vertices:
                    if not all(math.isfinite(value) for value in point):
                        raise ValueError("重建的 3MF 網格包含無效座標。")
                    emit(f'<vertex x="{point.x:.12g}" y="{point.y:.12g}" z="{point.z:.12g}"/>\n')
                emit("</vertices><triangles>\n")
                for a, b, c in faces:
                    if volume < 0:
                        b, c = c, b
                    emit(f'<triangle v1="{a}" v2="{b}" v3="{c}"/>\n')
                emit("</triangles></mesh></object>\n")
            emit("</resources><build>\n")
            for ident in range(1, count + 1):
                emit(f'<item objectid="{ident}"/>\n')
            emit("</build></model>")


def convert_preserving_fillet_trims(source, convert, Part):
    from sw2fc import build

    class TrimPreservingBuilder(build.Builder):
        def _pieces_on(self, shape, edge):
            pieces = super()._pieces_on(shape, edge)
            if len(pieces) > 1 and abs(sum(piece.Length for piece in pieces) - edge.Length) > 0.005:
                return []
            return pieces

        def _propagate_splits(self, built):
            # Rebuilding a periodic toroid with split circular edges can select
            # the complementary patch. Keep the original valid trim in that case.
            toroids = [(item, item[1]) for item in built
                       if isinstance(item[1].Surface, Part.Toroid)
                       and item[1].Area > 0 and item[1].isValid()]
            super()._propagate_splits(built)
            for item, original in toroids:
                rebuilt = item[1]
                if not rebuilt.isValid() or abs(rebuilt.Area - original.Area) > original.Area * 1e-6:
                    item[1] = original

    previous = build.Builder
    build.Builder = TrimPreservingBuilder
    try:
        return convert(source, keep_duplicates=True)
    finally:
        build.Builder = previous


def main():
    parser = argparse.ArgumentParser()
    for argument in ("source", "plugin", "preview", "step", "3mf"):
        parser.add_argument("-" + argument, required=argument in ("source", "plugin"))
    options = vars(parser.parse_args())
    python_dir = Path(sys.executable).resolve().parent
    dll_directories = []
    for directory in (python_dir, python_dir / "bin", python_dir / "Library" / "bin"):
        if directory.is_dir():
            sys.path.insert(0, str(directory))
            dll_directories.append(os.add_dll_directory(str(directory)))
    sys.path.insert(0, str(Path(options["plugin"]).resolve().parent.parent))
    try:
        import FreeCAD
        import Part
        from sw2fc.convert import convert
    except ImportError as error:
        raise RuntimeError("請選用 FreeCAD 隨附的 python.exe，以及 SolidWorks Import 外掛的 sw2fc/convert.py。" +
                           f" {error}") from error
    bodies, log = convert_preserving_fillet_trims(options["source"], convert, Part)
    shapes = [shape for _, shape, _ in bodies]
    failed = log.stats.get("failed_faces", 0)
    compound = shapes[0] if len(shapes) == 1 else Part.makeCompound(shapes)
    partial = failed or any(kind == "partial" for _, _, kind in bodies)
    saved = None
    mesh_error = None
    printable = None
    if options["3mf"] and not partial:
        try:
            printable = list(solid_meshes(shapes))
        except ValueError as error:
            mesh_error = error
    if (options["3mf"] and printable is None) or (options["preview"] and partial):
        try:
            from saved_mesh import meshes_from_part
            saved = meshes_from_part(options["source"], compound, FreeCAD)
        except Exception as error:
            mesh_error = ValueError(f"{mesh_error or 'FreeCAD 未能重建封閉實體。'} {error}")

    if saved is not None:
        report("configuration", "FreeCAD · 零件內附顯示網格")
        report("warning", "曲面重建未能產生封閉實體，預覽／3MF 使用檔案內附的封閉網格。")
    else:
        report("configuration", "FreeCAD · 預設組態")
        for warning in log.warnings:
            report("warning", warning)

    def export_step(path):
        if failed:
            raise ValueError(f"FreeCAD 無法完整重建零件，共 {failed} 個面失敗，已停止匯出 STEP。")
        if partial and saved is not None:
            report("warning", "STEP 仍是開放曲面。內附顯示網格只用於 3MF 和預覽。")
        compound.exportStep(path)

    def export_3mf(path):
        meshes = saved if saved is not None else printable
        if meshes is None:
            raise mesh_error or ValueError("無法取得封閉的 3MF 網格。")
        write_3mf(meshes, path)

    jobs = (
        ("preview", lambda path: write_preview(saved if saved is not None else (s.tessellate(0.12) for s in shapes), path)),
        ("step", export_step),
        ("3mf", export_3mf),
    )
    for name, convert_one in jobs:
        if options[name]:
            try:
                convert_one(options[name])
                report(name)
            except Exception as error:
                report(name + "_error", error)


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        report("error", error)
        sys.exit(1)
