# SPDX-License-Identifier: AGPL-3.0-only
"""Run the real stdio tools against an ephemeral, network-less Stalwart 1.4.0."""

import argparse
import base64
import contextlib
import http.client
import json
import secrets
import select
import subprocess
import tempfile
from pathlib import Path

from lab import ROOT, isolated, require

ACTIONS = ["create_mailboxes", "update_quota", "disable_mailboxes", "reset_password"]
DOMAIN = "air.test"


def private(path, value):
    path.touch(mode=0o600)
    path.write_text(value)


def service(server):
    domain = server.api("Domain/get")["list"][0]["id"]
    # A non-admin with the User base role plus only the needed management grants.
    grants = "sysDomainGet sysDomainQuery sysAccountGet sysAccountQuery sysAccountCreate sysAccountUpdate"
    data = {
        "@type": "User",
        "name": "operator",
        "domainId": domain,
        "roles": {"@type": "User"},
        "permissions": {"@type": "Merge", "enabledPermissions": {p: True for p in grants.split()}},
        "credentials": {"0": {"@type": "Password", "secret": secrets.token_urlsafe(25)}},
    }
    uid = server.api("Account/set", create={"service": data})["created"]["service"]["id"]
    spec = {"description": "Air isolated test", "permissions": {"@type": "Inherit"}}
    return server.api("ApiKey/set", accountId=uid, create={"test": spec})["created"]["test"]["secret"]


def user_session(server, email, password):
    conn = http.client.HTTPSConnection("127.0.0.1", server.port, timeout=12, context=server.client)
    try:
        credential = base64.b64encode(f"{email}:{password}".encode()).decode()
        conn.request("GET", "/jmap/session", headers={"Authorization": "Basic " + credential})
        response = conn.getresponse()
        info = json.loads(response.read())
        require(response.status == 200 and info.get("username") == email, "synthetic login failed")
    finally:
        conn.close()


class Agent:
    def __init__(self, process):
        self.process = process
        self.seq = 0
        self.transcript = []

    def request(self, method, params, notification=False):
        self.seq += 1
        req = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notification:
            req["id"] = self.seq
        self.process.stdin.write(json.dumps(req) + "\n")
        self.process.stdin.flush()
        if notification:
            return
        require(select.select([self.process.stdout], [], [], 150)[0], "MCP timeout")
        line = self.process.stdout.readline()
        require(line, "MCP disconnected")
        self.transcript.append(line)
        msg = json.loads(line)
        require(msg.get("id") == self.seq, "unexpected response id")
        require("result" in msg, f"{method} RPC error {msg.get('error', {}).get('code')}")
        return msg["result"]

    def call(self, name, arguments, error=None):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        data = result.get("structuredContent", {})
        if error:
            require(result.get("isError") and data.get("error") == error, "expected error " + error)
        else:
            require(not result.get("isError"), f"{name} failed: {data.get('error') or data.get('totals')}")
        return data

    def perform(self, name, fields):
        preview = self.call(name, fields)
        require(preview["preview"] and preview["confirm"], "no live preview")
        return self.call(name, {**fields, "confirm": preview["confirm"]})


@contextlib.contextmanager
def agent(binary, path, writable):
    proc = subprocess.Popen(
        [binary, "--config", path],
        text=True,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    client = Agent(proc)
    try:
        info = client.request(
            "initialize",
            {
                "protocolVersion": "2025-11-25",
                "clientInfo": {"name": "air-synthetic", "version": "1"},
                "capabilities": {},
            },
        )
        require("tools" in info["capabilities"], "missing tools")
        client.request("notifications/initialized", {}, notification=True)
        tools = client.request("tools/list", {})["tools"]
        expected = {"list_mailboxes"} | (set(ACTIONS) if writable else set())
        require({t["name"] for t in tools} == expected, "tool allowlist")
        yield client
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=6)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        client.transcript.append(proc.stderr.read())
        require(proc.returncode == 0, "stdio server exit")


def run(server, work, binaries):
    binary = binaries / "air-mail-mcp"
    delivery = binaries / "air-mail-delivery"
    identity = work / "test.key"
    recipient = subprocess.check_output([delivery, "keygen", identity], text=True).strip()
    key = service(server)
    private(work / "token", key)
    (work / "lab.crt").write_bytes(server.ca_certificate)
    state = work / "state"
    state.mkdir(mode=0o700)
    conf = work / "policy.json"
    policy = {
        "origin": server.origin,
        "allowed_domains": [DOMAIN],
        "api_key_file": str(work / "token"),
        "data_dir": str(state),
        "age_recipient": recipient,
        "ca_certificate": str(work / "lab.crt"),
        "max_batch": 100,
        "max_quota_mib": 4096,
        "protected_addresses": ["finance@air.test"],
    }
    private(conf, json.dumps(policy))
    target = {"domain": DOMAIN}
    with agent(binary, conf, False) as client:
        require(client.call("list_mailboxes", target)["total"] == 0, "privileged listing")
    print("Read-only tool discovery, protected accounts, verified TLS and dedicated API Key OK", flush=True)
    private(conf, json.dumps({**policy, "allowed_actions": ACTIONS}))
    check = subprocess.run([binary, "--config", conf, "--check"], capture_output=True, check=True)
    require(json.loads(check.stdout)["connected"], "check mode")
    server.omit_unset_ids = True
    check = subprocess.run([binary, "--config", conf, "--check"], capture_output=True, check=True)
    require(json.loads(check.stdout)["connected"], "sparse domain check")
    print("Regular and sparse JMAP directory projections OK", flush=True)
    spec = {**target, "series": {"prefix": "user", "start": 1, "width": 3, "count": 100}, "quota_mib": 3072}

    def decrypt(data):
        cipher = state / data["credentials_file"]
        require(cipher.stat().st_mode & 0o077 == 0, "public delivery")
        clear = work / "verified.json"
        subprocess.run([delivery, "open", identity, cipher, clear], check=True)
        require(clear.stat().st_mode & 0o077 == 0, "private output")
        values = json.loads(clear.read_text())
        clear.unlink()
        return values

    with agent(binary, conf, True) as client:
        create = "create_mailboxes"
        client.call(create, {**spec, "domain": "another.test"}, "domain_denied")
        client.call(create, {**spec, "quota_mib": 4097}, "quota_out_of_policy")
        client.call(
            create, {**spec, "series": {**spec["series"], "count": 101}}, "invalid_series_or_too_many_names"
        )
        client.call(create, {**target, "names": ["same", "same"], "quota_mib": 1}, "duplicate_local_part")
        preview = client.call(create, spec)
        require(
            not preview["local_approval_required"] and preview["preview_id"] == preview["confirm"][:8],
            "file-mode approval metadata",
        )
        require(
            preview["ready"] == 100 and client.call("list_mailboxes", target)["total"] == 0, "dry run wrote"
        )
        confirmed = {**spec, "confirm": preview["confirm"]}
        client.call(create, {**confirmed, "quota_mib": 3073}, "stale_confirmation_preview_again")
        print("Domain, quota, count, duplicates, plan binding and zero-write preview OK", flush=True)
        result = client.call(create, confirmed)
        require(
            result["totals"]["succeeded"] == len(result["archive_review"]) == 100, "unexpected create count"
        )
        passwords = decrypt(result)
        expected = {f"user{i:03}@air.test" for i in range(1, 101)}
        require(set(passwords) == expected and len(set(passwords.values())) == 100, "delivery mismatch")
        require(not (state / "PENDING").exists() and not list(state.glob("*/recovery.age")), "stale journal")
        print(
            "100 users created, independent encrypted credentials recovered, archive review list OK",
            flush=True,
        )
        client.call(create, confirmed, "unknown_or_used_confirmation")
        duplicate = client.call(create, spec)
        require(duplicate["ready"] == 0 and not duplicate["confirm"], "duplicate created")
        first = client.call("list_mailboxes", {**target, "limit": 37})
        rest = client.call("list_mailboxes", {**target, "limit": 100, "offset": first["next_offset"]})
        rows = first["mailboxes"] + rest["mailboxes"]
        require(len(rows) == 100 and {v["email"] for v in rows} == expected, "pagination")
        require(all(v["quota_bytes"] == 3221225472 for v in rows), "incorrect initial quota")
        user_session(server, "user001@air.test", passwords["user001@air.test"])
        print(
            "One-shot confirmation, retries, pagination, 3 GiB quotas and real synthetic login OK", flush=True
        )
        opts = {
            **target,
            "names": ["admin", "operator", "finance", "nonexistent", "user001", "user002"],
            "quota_mib": 4096,
        }
        updated = client.perform("update_quota", opts)
        require(updated["totals"]["succeeded"] == 2 and updated["totals"]["skipped"] == 4, "protection")
        q = client.call("list_mailboxes", {**target, "prefix": "user001"})
        require(q["mailboxes"][0]["quota_bytes"] == 4294967296, "quota readback")
        many = {**target, "names": [f"user{i:03}" for i in range(4, 31)], "quota_mib": 2048}
        require(client.perform("update_quota", many)["totals"]["succeeded"] == 27, "multi-batch update")
        require(client.call("update_quota", many)["ready"] == 0, "multi-batch readback")
        first_id = server.api("Account/query", filter={"name": "user001"})["ids"][0]
        other_key = server.api(
            "ApiKey/set",
            accountId=first_id,
            create={"kept": {"description": "keep", "permissions": {"@type": "Inherit"}}},
        )["created"]["kept"]
        reset = client.perform("reset_password", {**target, "name": "user001"})
        rotated = decrypt(reset)
        require(rotated["user001@air.test"] != passwords["user001@air.test"], "password not rotated")
        user_session(server, "user001@air.test", rotated["user001@air.test"])
        kept = server.api("ApiKey/get", accountId=first_id, ids=[other_key["id"]])["list"]
        require(len(kept) == 1 and kept[0]["description"] == "keep", "other credential removed")
        disable = {**target, "names": ["user002", "user003"]}
        before_change = client.call("disable_mailboxes", disable)["confirm"]
        third_id = server.api("Account/query", filter={"name": "user003"})["ids"][0]
        server.api(
            "Account/set",
            update={
                third_id: {
                    "permissions": {"@type": "Merge", "disabledPermissions": {"authenticateWithAlias": True}}
                }
            },
        )
        client.call(
            "disable_mailboxes", {**disable, "confirm": before_change}, "stale_confirmation_preview_again"
        )
        require(client.perform("disable_mailboxes", disable)["totals"]["succeeded"] == 2, "suspend")
        require(client.call("disable_mailboxes", disable)["ready"] == 0, "repeat suspension")
        blocked = client.call("reset_password", {**target, "name": "user002"})
        require(blocked["ready"] == 0 and blocked["items"][0]["status"] == "login_disabled", "disabled reset")
        require(
            client.call("list_mailboxes", {**target, "prefix": "user002"})["mailboxes"][0]["suspended"],
            "suspension status",
        )
        flags = server.api("Account/get", ids=[third_id], properties=["permissions"])["list"][0][
            "permissions"
        ]["disabledPermissions"]
        require(
            all(flags.get(k) for k in ["authenticate", "emailReceive", "emailSend", "authenticateWithAlias"]),
            "lost permission",
        )
        print(
            "Protected targets skipped, quota readback, rotation/login, stale plan denial and suspension OK",
            flush=True,
        )
        # Real directory conflict. The alias must not get a generated or delivered password.
        server.api(
            "Account/set",
            update={
                first_id: {
                    "aliases/0": {"name": "reserved", "domainId": server.api("Domain/get")["list"][0]["id"]}
                }
            },
        )
        partial = {**target, "names": ["reserved", "available"], "quota_mib": 512}
        ticket = client.call(create, partial)["confirm"]
        data = client.request("tools/call", {"name": create, "arguments": {**partial, "confirm": ticket}})
        report = data["structuredContent"]
        require(
            data.get("isError") and report["totals"]["failed"] == 1 and report["totals"]["succeeded"] == 1,
            "partial result",
        )
        successful = decrypt(report)
        require(set(successful) == {"available@air.test"}, "delivered failed user's password")
        print("Alias conflict isolated, only the successful password delivered", flush=True)
        # Simulate a committed batch whose response never reached the client.
        lost = {**target, "series": {"prefix": "lost", "start": 1, "count": 26, "width": 3}, "quota_mib": 256}
        ticket = client.call(create, lost)["confirm"]
        server.drop_next_set_reply = True
        data = client.request("tools/call", {"name": create, "arguments": {**lost, "confirm": ticket}})
        report = data["structuredContent"]
        require(
            data.get("isError")
            and report["pending"]
            and report["totals"]["unknown"] == 25
            and report["totals"]["not_sent"] == 1
            and not report["credentials_file"],
            "unknown handling",
        )
        require(
            (state / "PENDING").read_text() == ticket and (state / ticket / "recovery.age").exists(),
            "no recovery material",
        )
        client.call(create, lost, "reconcile_pending_operation_first")
        require(
            client.call("list_mailboxes", {**target, "prefix": "lost"})["total"] == 25, "retry after unknown"
        )
        fallback = decrypt({"credentials_file": str(Path(ticket) / "recovery.age")})
        user_session(server, "lost001@air.test", fallback["lost001@air.test"])
        print(
            "Commit without acknowledgement: 25 unknown, 1 unsent, no replay, encrypted recovery verified",
            flush=True,
        )
    evidence = "".join(client.transcript) + "".join(p.read_text() for p in state.glob("*/report.json"))
    require(
        all(
            v not in evidence
            for v in [
                key,
                other_key["secret"],
                identity.read_text().strip(),
                *passwords.values(),
                *rotated.values(),
                *successful.values(),
                *fallback.values(),
            ]
        ),
        "secret in transcript",
    )
    print("No plaintext secrets found in MCP results, stderr or operation reports")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--release", action="store_true")
    group.add_argument("--bin-dir", type=Path)
    args = parser.parse_args()
    binaries = args.bin_dir or ROOT / "apps/mcp/target" / ("release" if args.release else "debug")
    with tempfile.TemporaryDirectory() as tmp, isolated() as lab:
        run(lab, Path(tmp).resolve(), binaries)
