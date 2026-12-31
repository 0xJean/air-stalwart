# SPDX-License-Identifier: AGPL-3.0-only
"""Bundle only reviewed build inputs and the clean Vite output."""

import json
import re
import zipfile
from io import BytesIO

from check import ADMIN, ROOT, load_source, require
from upstream import digest


def pack(files):
    output = BytesIO()
    with zipfile.ZipFile(output, "w") as archive:
        for name, data in sorted(files.items()):
            info = zipfile.ZipInfo(name, (2026, 12, 31, 0, 0, 0))
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    return output.getvalue()


def build():
    sources = load_source()
    source = pack(sources)
    dist = ADMIN / "dist"
    files = {}
    for path in dist.rglob("*"):
        require(not path.is_symlink(), "Links are not release inputs")
        if not path.is_file():
            continue
        name = path.relative_to(dist).as_posix()
        require(
            name in {"index.html", "logo.svg", "oauth-client.json", "stalwart-app.json", "THIRD-PARTY.md"}
            or re.fullmatch(r"assets/[a-zA-Z0-9_.-]+\.(?:js|css|woff2|svg)", name),
            "Review asset: " + name,
        )
        files[name] = path.read_bytes()
    manifest = json.loads(files["stalwart-app.json"])
    require(manifest == {"id": "webui", "version": "2.3.1", "minServerVersion": "1.2.4"}, "Review manifest")
    for name in ("logo.svg", "oauth-client.json"):
        require(files[name] == sources["apps/admin/public/" + name], "Public asset mismatch")
    require(
        b'<base href="/" />' in files["index.html"] and b"Air Mail" in files["index.html"],
        "Missing base or brand",
    )
    require(
        b"react" in files["THIRD-PARTY.md"] and b"lucide" in files["THIRD-PARTY.md"],
        "Missing third-party credits",
    )
    for font in ("inter", "jetbrains-mono", "plus-jakarta-sans"):
        license_path = ADMIN / "node_modules/@fontsource-variable" / font / "LICENSE"
        files["THIRD-PARTY.md"] += f"\n\n## {font}\n\n".encode() + license_path.read_bytes()
    files.update(
        {"air-source.zip": source, "LICENSE.txt": sources["LICENSE"], "NOTICE.txt": sources["NOTICE.md"]}
    )
    release = ROOT / "output/release"
    release.mkdir(parents=True, exist_ok=True)
    sums = []
    for name, data in [("air-source.zip", source), ("webui.zip", pack(files))]:
        (release / name).write_bytes(data)
        sums.append(digest(data) + "  " + name)
        print(name, len(data), "bytes")
    (release / "SHA256SUMS").write_text("\n".join(sums) + "\n")


if __name__ == "__main__":
    build()
