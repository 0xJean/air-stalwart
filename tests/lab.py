"""Disposable, loopback-only Stalwart 1.4.0. No existing account or data is used."""

import argparse
import base64
import contextlib
import gzip
import hashlib
import http.client
import json
import os
import re
import secrets
import subprocess
import time
import zipfile
from pathlib import Path

from loopback import connect

ROOT = Path(__file__).resolve().parents[1]
IMAGE = "stalwartlabs/stalwart:v1.4.0"


def docker(*args, data=None):
    return (
        subprocess.run(["docker", *args], input=data, check=True, stdout=subprocess.PIPE, timeout=60)
        .stdout.decode()
        .strip()
    )


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


class Lab:
    def __init__(self):
        self.name = "air-ui-" + secrets.token_hex(6)
        self.auth = ""
        self.child = None
        self.secure = False

    def request(self, path, body=None, auth=False):
        headers = {"Content-Type": "application/json"} if body else {}
        if auth:
            headers["Authorization"] = "Basic " + base64.b64encode(self.auth.encode()).decode()
        conn = http.client.HTTPSConnection("127.0.0.1", self.port, timeout=10, context=self.client)
        try:
            conn.request("POST" if body else "GET", path, body, headers)
            res = conn.getresponse()
            data = res.read()
            if res.getheader("Content-Encoding") == "gzip":
                data = gzip.decompress(data)
            if res.status == 302:
                from urllib.parse import urlsplit

                follow = urlsplit(res.getheader("Location")).path
                if follow.startswith("/api/schema/") and path == "/api/schema":
                    return self.request(follow, auth=True)

            require(res.status == 200, f"{path} HTTP {res.status}")
            return data
        finally:
            conn.close()

    def api(self, method, **args):
        name = "x:" + method
        body = json.dumps(
            {
                "using": ["urn:ietf:params:jmap:core", "urn:stalwart:jmap"],
                "methodCalls": [[name, args, "m"]],
            }
        ).encode()
        kind, value, _ = json.loads(self.request("/jmap/", body, True))["methodResponses"][0]
        require(
            kind == name and not any(value.get(x) for x in ("notUpdated", "notCreated", "notDestroyed")),
            method + " failed: " + str(value.get("type", "invalid parameters")),
        )
        return value

    def start(self, initial=False):
        cmd = """
        set -eu
        if read temporary && test -n "$temporary"; then
          export STALWART_RECOVERY_ADMIN="admin:$temporary"
        fi
        echo $$ >/tmp/pid
        exec /usr/local/bin/stalwart --config /etc/stalwart/config.json
        """
        self.child = subprocess.Popen(
            ["docker", "exec", "-i", self.name, "/bin/sh", "-ec", cmd],
            stdin=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        temporary = secrets.token_hex(25) if initial else ""
        if initial:
            self.auth = "admin:" + temporary
        self.child.stdin.write((temporary + "\n").encode())
        self.child.stdin.close()
        for i in range(45):
            try:
                self.request("/healthz/live")
                return
            except (OSError, RuntimeError, http.client.HTTPException):
                require(self.child.poll() is None, "Stalwart stopped")
                time.sleep(0.2)
        raise RuntimeError("No health response on loopback")

    def restart(self):
        docker("exec", self.name, "sh", "-ec", 'kill -TERM "$(cat /tmp/pid)"')
        self.child.wait(timeout=18)
        self.secure = True
        self.start()

    def bootstrap(self):
        self.start(True)
        props = {
            "defaultDomain": "air.test",
            "defaultHostname": "mail.air.test",
            "tracer": {"@type": "Stdout", "enable": False},
            "dataStore": {"@type": "Sqlite", "path": "/var/lib/stalwart/"},
            "requestTlsCertificate": False,
            "generateDkimKeys": False,
            "publishMx": False,
        }
        uid = self.api("Bootstrap/set", update={"singleton": props})["updated"]["singleton"]
        self.auth = uid["username"] + ":" + uid["secret"]
        self.restart()
        print("Bootstrapped", self.origin, flush=True)

    def install(self, path):
        filename = "/tmp/" + secrets.token_hex(5) + ".zip"
        docker("exec", "-i", self.name, "sh", "-ec", "cat > " + filename, data=path.read_bytes())
        (app,) = self.api("Application/get")["list"]
        self.api("Application/set", update={app["id"]: {"resourceUrl": "file://" + filename}})
        self.restart()


@contextlib.contextmanager
def isolated():
    require(
        not os.environ.get("DOCKER_HOST")
        and docker("context", "inspect", "--format", "{{.Endpoints.docker.Host}}").startswith("unix://"),
        "use a local Docker socket",
    )
    info = json.loads(docker("image", "inspect", IMAGE))[0]
    require(
        "stalwartlabs/stalwart@sha256:268bd7156574885e3ef61bda9875a3cf264210461a006930543af978854c1353"
        in info["RepoDigests"],
        "Unexpected Docker image",
    )
    lab = Lab()
    mounts = []
    for path in ("/tmp", "/etc/stalwart", "/var/lib/stalwart", "/var/log/stalwart"):
        mounts.extend(["--tmpfs", path + ":rw,nosuid,nodev,noexec,mode=0700,uid=2000,gid=2000"])
    with connect(lab) as port:
        lab.port = port
        lab.origin = f"https://127.0.0.1:{port}"
        docker(
            "run",
            "-d",
            "--pull=never",
            "--name",
            lab.name,
            "--platform",
            "linux/amd64",
            "--network",
            "none",
            "--user",
            "2000:2000",
            "--cap-drop=ALL",
            "--cap-add=NET_BIND_SERVICE",
            "--read-only",
            "--security-opt=no-new-privileges",
            *mounts,
            "-e",
            "STALWART_PUBLIC_URL=" + lab.origin,
            "--entrypoint",
            "/bin/sleep",
            IMAGE,
            "3600",
        )
        try:
            require(
                docker("exec", lab.name, "/usr/local/bin/stalwart", "--version") == "1.4.0",
                "engine version",
            )
            lab.bootstrap()
            yield lab
        finally:
            docker("rm", "-fv", lab.name)
            if lab.child:
                lab.child.wait(timeout=10)


def add_reader(server):
    domain = server.api("Domain/get")["list"][0]["id"]
    password = secrets.token_hex(24)
    salt = os.urandom(24)
    encoded = (
        "{SSHA512}" + base64.b64encode(hashlib.sha512(password.encode() + salt).digest() + salt).decode()
    )
    item = {
        "@type": "User",
        "name": "reader",
        "domainId": domain,
        "roles": {"@type": "User"},
        "credentials": {"0": {"@type": "Password", "secret": encoded}},
    }
    key = server.api("Account/set", create={"user": item})["created"]["user"]["id"]
    return key, password


def verify(server, air, package):
    from concurrent.futures import ThreadPoolExecutor

    with zipfile.ZipFile(package) as archive, ThreadPoolExecutor(max_workers=4) as pool:
        for base in ("/admin/", "/account/"):
            html = server.request(base)
            require(f'<base href="{base}"'.encode() in html, "Incorrect mount " + base)
            require((b"Air Mail" in html) == air, "Unexpected branding " + base)
            pattern = r'(?:src|href)="(?:\./)?(assets/[^"]+)"'
            assets = re.findall(pattern, html.decode())
            require(
                assets == re.findall(pattern, archive.read("index.html").decode()), "Asset list mismatch"
            )
            require(
                any(a.endswith(".css") for a in assets) and any(a.endswith(".js") for a in assets),
                "Empty application",
            )
            for asset, data in zip(assets, pool.map(server.request, [base + a for a in assets])):
                require(data == archive.read(asset), "Asset mismatch: " + asset)
            if air:
                require(not any(n.endswith((".zip", ".map")) for n in archive.namelist()), "Embedded source")
                for asset in [server.theme, "air-mark-v1.svg"]:
                    require(server.request(base + asset) == archive.read(asset), "Login asset mismatch")
            print("Verified mount and assets", base, flush=True)


def verify_catalog(server):
    """Test the metadata used for presentation without recording a live schema."""
    schema = json.loads(server.request("/api/schema", auth=True))
    labels = json.loads((ROOT / "packages/i18n/schema.zh.json").read_text())
    keys = {"label", "title", "subtitle", "valueLabel", "keyLabel", "pluralName", "singularName"}

    def check_items(items, attributes):
        if isinstance(items, list):
            for part in items:
                check_items(part, attributes)
        if isinstance(items, dict):
            for attr, part in items.items():
                if attr in attributes and isinstance(part, str) and part:
                    require(part in labels, "Missing display translation: " + part)
                elif isinstance(part, (list, dict)):
                    check_items(part, attributes)

    check_items(schema["layouts"], {"name"})
    check_items(schema["lists"], keys)
    required_forms = (
        "Account",
        "UserAccount",
        "GroupAccount",
        "ResourceAccount",
        "AccountSettings",
        "AccountPassword",
        "Application",
        "MailingList",
        "DkimSignature",
        "Domain",
        "QueuedMessage",
        "AppPassword",
        "Passkey",
        "ApiKey",
    )
    for form in required_forms:
        check_items(schema["forms"]["x:" + form], keys)
    print(
        "Checked presentation labels in",
        len(schema["lists"]),
        "list definitions and",
        len(required_forms),
        "core forms",
        flush=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rollback", type=Path)
    args = parser.parse_args()
    build = ROOT / "output/release"
    package = build / "webui.zip"
    if args.rollback:
        with zipfile.ZipFile(args.rollback) as z:
            require(
                json.loads(z.read("stalwart-app.json"))["id"] == "webui", "Unexpected original application"
            )
            require(b"Air Mail" not in z.read("index.html"), "Supply an original upstream package")
    with isolated() as server:
        verify_catalog(server)
        key, password = add_reader(server)
        with zipfile.ZipFile(package) as archive:
            (server.theme,) = [n for n in archive.namelist() if re.fullmatch("assets/air-auth-[0-9a-f]{12}[.]css", n)]
        server.install(package)
        verify(server, True, package)
        fixture = dict(
            origin=server.origin, key=server.spki, admin=server.auth.partition(":")[2], reader=password
        )
        subprocess.run(
            ["node", "tests/browser.mjs"],
            cwd=ROOT,
            input=json.dumps(fixture).encode(),
            check=True,
            timeout=150,
        )
        before = server.api("Account/get", ids=[key], properties=["id", "name", "description"])["list"]
        require(
            before
            and before[0]["name"] == "reader"
            and before[0].get("description", "").startswith("Air reader "),
            "Personal settings did not persist to Stalwart",
        )
        if args.rollback:
            server.install(args.rollback)
            verify(server, False, args.rollback)
            print("Rolled back WebUI", flush=True)
            server.install(package)
            verify(server, True, package)
        accounts = server.api("Account/get", ids=[key], properties=["id", "name", "description"])["list"]
        require(accounts == before, "Fixture account missing")
        print("Fixture account preserved")


if __name__ == "__main__":
    main()
