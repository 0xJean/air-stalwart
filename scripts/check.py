# SPDX-License-Identifier: AGPL-3.0-only
"""Fail closed when the source projection or the package contents change."""

import json
import os
import re

from upstream import LOCK, PIN, ROOT, SEL, URL, digest

ADMIN = ROOT / "apps/admin"
EXTRA = """
.gitignore LICENSE README.md README.en.md NOTICE.md upstream.json package.json package-lock.json
docs/install.md docs/install.en.md docs/development.md .github/workflows/ci.yml
docs/assets/air.svg docs/assets/admin-zh.png docs/assets/admin-en.png
docs/assets/account-zh.png docs/assets/account-en.png
docs/assets/create-zh.png docs/assets/create-en.png
docs/assets/login-blue.png docs/assets/login-lagoon.png
apps/admin/public/logo.svg apps/admin/src/components/common/AirTools.tsx
apps/admin/src/i18n/labels.ts
apps/mcp/.gitignore apps/mcp/Cargo.toml apps/mcp/Cargo.lock apps/mcp/README.md
apps/mcp/policy.example.json apps/mcp/client.example.json
apps/mcp/src/credentials.rs apps/mcp/src/macos.rs
apps/mcp/src/main.rs apps/mcp/src/apply.rs apps/mcp/src/input.rs apps/mcp/src/jmap.rs
apps/mcp/src/journal.rs apps/mcp/src/plan.rs apps/mcp/src/policy.rs apps/mcp/src/bin/air-mail-delivery.rs
packages/tokens/design.json packages/icons/wave.svg packages/themes/variables.css
packages/themes/admin.css packages/ui/layout.css packages/ui/auth.css packages/i18n/zh.json packages/i18n/schema.zh.json
scripts/check.py scripts/package.py scripts/tokens.mjs scripts/upstream.py
tests/lab.py tests/loopback.py tests/browser.mjs tests/ui.test.mjs tests/mcp.py
""".split()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def load_source():
    lock = json.loads(LOCK.read_text())
    require((lock["url"], lock["revision"], lock["version"]) == (URL, PIN, "2.3.1"), "Review upstream pin")
    require(
        (len(lock["files"]), len(lock["excluded"]), sum(lock["snippets"].values())) == (314, 32, 7),
        "Review community projection",
    )
    require(not any(k.startswith("VITE_") for k in os.environ), "Remove VITE_ overrides")
    for base in (ROOT, ADMIN):
        require(not list(base.glob(".env*")), "Remove local env files before packaging")
    paths = set(EXTRA) | {"apps/admin/" + p for p in lock["files"]}
    for folder in (
        ADMIN / "src", ADMIN / "public", ROOT / "apps/mcp/src",
        ROOT / "packages", ROOT / "tests", ROOT / "scripts",
    ):
        for item in folder.rglob("*"):
            if item.is_file() and "__pycache__" not in item.parts and item.name != ".DS_Store":
                require(item.relative_to(ROOT).as_posix() in paths, "Unreviewed input: " + item.name)
    result = {}
    for name in sorted(paths):
        path = ROOT / name
        require(path.resolve() == path and path.is_file(), "Invalid source path: " + name)
        data = path.read_bytes()
        if name.startswith("apps/mcp/src/"):
            require(data.startswith(b"// SPDX-License-Identifier: AGPL-3.0-only"), "Review license: " + name)
        if name.startswith("apps/admin/"):
            rel = path.relative_to(ADMIN).as_posix()
            require(rel not in lock["excluded"] and ".sel." not in name, "Excluded module: " + name)
            if rel.startswith("src/") and path.suffix != ".json":
                require(
                    b"SPDX-License-Identifier: AGPL-3.0-only" in data[:500]
                    and not SEL.search(data)
                    and b"SPDX-Snippet" not in data,
                    "Review license: " + name,
                )
                if rel in lock["files"] and lock["files"][rel] != digest(data):
                    require(b"Modified by Air contributors" in data[:500], "Add change notice: " + name)
            if rel in ("package-lock.json", "package.json", "LICENSES/AGPL-3.0-only.txt"):
                require(lock["files"][rel] == digest(data), "Review dependency or license change: " + name)
        require(
            not re.search(
                rb"-----BEGIN (?:\w+ )?PRIVATE KEY-----|/Users/[a-zA-Z0-9_.-]+/|/home/[a-zA-Z0-9_.-]+/",
                data,
            ),
            "Local data in " + name,
        )
        result[name] = data
    require(result["LICENSE"] == result["apps/admin/LICENSES/AGPL-3.0-only.txt"], "License mismatch")
    return result


if __name__ == "__main__":
    print("Checked", len(load_source()), "source files")
