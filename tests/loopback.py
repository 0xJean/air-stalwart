"""Test transport for the network-less Docker fixture on Docker Desktop."""

import base64
import contextlib
import gzip
import hashlib
import http.server
import json
import ssl
import subprocess
import tempfile
import threading
from pathlib import Path


@contextlib.contextmanager
def connect(lab):
    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            local = f"127.0.0.1:{self.server.server_port}"
            if self.headers.get("Host") != local or not self.path.startswith("/"):
                return self.send_error(400)
            n = int(self.headers.get("Content-Length", "0"))
            if n < 0 or n > 2**20:
                return self.send_error(413)
            skip = {
                "content-length",
                "accept-encoding",
                "transfer-encoding",
                "connection",
                "expect",
                "proxy-connection",
            }
            headers = "".join(f"{k}: {v}\n" for k, v in self.headers.items() if k.lower() not in skip)
            body = self.rfile.read(n) if n else b""
            # Only this fixture's loopback, no redirects. Headers stay in the pipe.
            args = [
                "docker",
                "exec",
                "-i",
                lab.name,
                "sh",
                "-ec",
                (
                    'head -c "$1" >"/tmp/$2.req"; trap \'rm -f "/tmp/$2.req"\' EXIT; '
                    'exec 3<"/tmp/$2.req"; curl -q --insecure --max-time 15 -gsSi --http1.1 --header @/dev/fd/3 -X "$3" "$4" ${5:+"$5"} ${6:+"$6"}'
                ),
                "http",
                str(len(headers.encode())),
                str(threading.get_ident()),
                self.command,
                ("https://127.0.0.1:443" if lab.secure else "http://127.0.0.1:8080") + self.path,
            ]
            if body:
                args.extend(["--data-binary", "@-"])
            proc = subprocess.run(
                args, check=False, input=headers.encode() + body, capture_output=True, timeout=20
            )
            if proc.returncode or not proc.stdout.startswith(b"HTTP/"):
                return self.send_error(503)
            head, _, data = proc.stdout.partition(b"\r\n\r\n")
            # Simulate a disconnect *after* Stalwart committed a synthetic batch.
            if getattr(lab, "drop_next_set_reply", False) and b'"x:Account/set"' in body:
                lab.drop_next_set_reply = False
                self.close_connection = True
                return
            lines = head.decode("latin1").split("\r\n")
            # Some Stalwart 1.4 installations omit unset optional references.
            # Only change GET object projections, never touch Account/set acknowledgements.
            if getattr(lab, "omit_unset_ids", False) and any(
                method in body for method in [b'"x:Account/get"', b'"x:Domain/get"']
            ):
                if any(line.lower() == "content-encoding: gzip" for line in lines):
                    data = gzip.decompress(data)
                    skip.add("content-encoding")
                response = json.loads(data)
                for method, result, _ in response.get("methodResponses", []):
                    if method in ("x:Account/get", "x:Domain/get"):
                        for obj in result["list"]:
                            for key in ("directoryId", "memberTenantId", "externalId"):
                                if obj.get(key) is None:
                                    obj.pop(key, None)
                data = json.dumps(response).encode()
            # Mirror the gateway's single markup insertion without touching the sign-in scripts.
            theme = getattr(lab, "theme", None)
            if theme and self.path.split("?", 1)[0] == "/login" and lines[0].split()[1] == "200":
                if any(line.lower() == "content-encoding: gzip" for line in lines):
                    data = gzip.decompress(data)
                    skip.add("content-encoding")
                tag = b'<link rel="icon" type="image/svg+xml" href="/admin/air-mark-v1.svg">'
                tag += f'<link rel="stylesheet" href="/admin/{theme}">'.encode()
                data = data.replace(b"</head>", tag + b"</head>", 1)
            self.send_response(int(lines[0].split()[1]))
            for line in lines[1:]:
                key, _, value = line.partition(":")
                if key.lower() not in skip | {"date", "server"}:
                    self.send_header(key, value.strip())
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            with contextlib.suppress(ConnectionResetError, BrokenPipeError, ssl.SSLEOFError):
                self.wfile.write(data)

        do_POST = do_GET
        do_OPTIONS = do_GET

    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as listener:
        with tempfile.TemporaryDirectory() as tmp:
            cert, key = tmp + "/cert.pem", tmp + "/key.pem"
            subprocess.run(
                [
                    "openssl",
                    "req",
                    "-x509",
                    "-nodes",
                    "-newkey",
                    "rsa:2048",
                    "-days",
                    "1",
                    "-subj",
                    "/CN=127.0.0.1",
                    "-addext",
                    "subjectAltName=IP:127.0.0.1",
                    "-addext",
                    "basicConstraints=critical,CA:FALSE",
                    "-keyout",
                    key,
                    "-out",
                    cert,
                ],
                check=True,
                capture_output=True,
            )
            pubkey = subprocess.check_output(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"])
            lab.spki = base64.b64encode(hashlib.sha256(pubkey).digest()).decode()
            server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            server.load_cert_chain(cert, key)
            lab.ca_certificate = Path(cert).read_bytes()
            lab.client = ssl.create_default_context(cafile=cert)
            listener.socket = server.wrap_socket(listener.socket, server_side=True)
        thread = threading.Thread(target=listener.serve_forever, daemon=True)
        thread.start()
        try:
            yield listener.server_port
        finally:
            listener.shutdown()
            thread.join()
