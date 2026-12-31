"""Project an exact WebUI revision onto redistributable community sources."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import re
import subprocess
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / "upstream.json"
PIN = "82f2907ffdc7f05d88d7fd7ae1d9418f7ab694a4"
URL = "https://github.com/stalwartlabs/webui.git"
KEEP = set(
    "package.json package-lock.json index.html tsconfig.app.json tsconfig.json tsconfig.node.json vite.config.ts eslint.config.js .prettierrc .gitignore public/oauth-client.json LICENSES/AGPL-3.0-only.txt".split()
)
SEL = re.compile(rb"SPDX-License-Identifier:\s*LicenseRef-SEL\b")
DUAL = b"SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-SEL"
SNIPPET = re.compile(rb"^ *// SPDX-SnippetBegin\n.*?^ *// SPDX-SnippetEnd\n", re.M | re.S)


def digest(content):
    return hashlib.sha256(content).hexdigest()


def project(revision):
    archive = subprocess.check_output(["git", "archive", "--format=tar", revision], cwd=ROOT)
    files, excluded, snippets = {}, [], {}
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        for f in tar:
            name = f.name
            if not f.isfile() or (not name.startswith("src/") and name not in KEEP):
                continue
            data = tar.extractfile(f).read()
            if name.startswith("src/") and name != "src/i18n/en.json":
                if DUAL not in data[:400]:
                    if SEL.search(data[:400]):
                        excluded.append(name)
                        continue
                    raise ValueError("Review new license: " + name)
                parts = SNIPPET.findall(data)
                if parts:
                    if not all(SEL.search(part) for part in parts):
                        raise ValueError("Review new snippet: " + name)
                    snippets[name] = len(parts)
                    data = SNIPPET.sub(b"", data)
                if SEL.search(data) or b"SPDX-Snippet" in data:
                    raise ValueError("Unresolved license: " + name)
            files[name] = data
    return files, {
        "url": URL,
        "revision": revision,
        "version": json.loads(files["package.json"])["version"],
        "excluded": sorted(excluded),
        "snippets": snippets,
        "files": {k: digest(v) for k, v in sorted(files.items())},
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path, help="New review directory. Never modifies the working tree.")
    p.add_argument("--revision", default=PIN)
    a = p.parse_args()
    if not re.fullmatch("[a-f0-9]{40}", a.revision):
        p.error("use the full commit id")
    files, lock = project(a.revision)
    if a.revision == PIN and json.loads(LOCK.read_text()) != lock:
        raise SystemExit("projection differs from upstream.json")
    a.out.mkdir(parents=True, exist_ok=False)
    for name, content in files.items():
        path = a.out / "apps/admin" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
    (a.out / "upstream.json").write_text(json.dumps(lock, indent=2) + "\n")
    print(
        "Projected",
        len(files),
        "files, excluded",
        len(lock["excluded"]),
        "files and",
        sum(lock["snippets"].values()),
        "snippets",
    )


if __name__ == "__main__":
    main()
