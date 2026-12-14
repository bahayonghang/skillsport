"""#124. Run only in a trusted lab kit. Never installs, signs or publishes."""
import argparse
from contextlib import closing, contextmanager
import hashlib
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import sqlite3
from pathlib import Path
import subprocess
import threading

HOST = "127.0.0.1"
PORT = 19124
BASE = f"http://{HOST}:{PORT}"
TARGETS = ("windows-x86_64-nsis", "windows-x86_64")
NSIS = "skillport_2.0.0_windows_x64_nsis.exe"
ARTIFACTS = (NSIS, NSIS+".sig", "latest.json", "skillport_2.0.0_windows_x64.msi",
             "skillport_2.0.0_windows_x64.zip")
VERIFIERS = ("legacy-verifier.exe", "skillport-release-verifier.exe")
PREFS = ("ui_language_v2", "theme_v2", "central_sidebar_pinned_v2", "logs_density_v2",
         "settings_sections_collapsed_v2")
FILES = ("lab-config.json", "LAB-ONLY-1.1.4-nsis.exe", "LAB-ONLY-1.1.4-msi.msi",
         *VERIFIERS, *("rehearsal/"+name for name in ARTIFACTS))


def routes(metadata, signature, installer):
    platforms = metadata["platforms"]
    if (metadata["version"] != "2.0.0" or set(platforms) != set(TARGETS)
            or not signature or not installer):
        raise ValueError("unexpected rehearsal")
    for item in platforms.values():
        if item["signature"] != signature or not item["url"].endswith("/"+NSIS):
            raise ValueError("inconsistent updater target")
    local = {key: metadata[key] for key in ("version", "pub_date") if key in metadata}
    local["platforms"] = {key: dict(url=BASE+"/"+NSIS, signature=signature) for key in TARGETS}
    return {"/latest.json": json.dumps(local).encode(), "/"+NSIS: installer}


@contextmanager
def server(payloads, port=PORT):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            if self.headers.get("Host") != f"{HOST}:{self.server.server_port}" or self.path not in payloads:
                self.send_error(404)
                return
            payload = payloads[self.path]
            self.send_response(200)
            self.send_header("Content-Type", "application/json" if self.path == "/latest.json"
                             else "application/octet-stream")
            self.send_header("Content-Length", str(len(payload)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(payload)

    with ThreadingHTTPServer((HOST, port), Handler) as httpd:
        thread = threading.Thread(target=httpd.serve_forever, daemon=True)
        thread.start()
        try:
            yield httpd
        finally:
            httpd.shutdown()
            thread.join()


def check(httpd, payloads):
    for path in (*payloads, "/", "/../lab-config.json", "/latest.json?key", "/legacy-verifier.exe"):
        conn = http.client.HTTPConnection(HOST, httpd.server_port, timeout=10)
        try:
            conn.request("GET", path)
            response = conn.getresponse()
            if path in payloads:
                if response.status != 200 or response.read() != payloads[path]:
                    raise ValueError("unexpected HTTP response")
            elif response.status != 404:
                raise ValueError("unexpected route")
        finally:
            conn.close()


def inventory(root):
    result = {}
    for name in FILES:
        path = root / name
        if path.resolve(strict=True) != path or not path.is_file():
            raise ValueError("expected regular kit files")
        result[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    return result


def verify(root):
    config = root / "lab-config.json"
    updater = json.loads(config.read_bytes())["plugins"]["updater"]
    if (updater["endpoints"] != [BASE+"/latest.json"]
            or updater["dangerousInsecureTransportProtocol"] is not True):
        raise ValueError("lab must be loopback only")
    assets = root / "rehearsal"
    signature = assets / (NSIS+".sig")
    payloads = routes(json.loads((assets / "latest.json").read_bytes()),
                      signature.read_text("ascii").strip(), (assets / NSIS).read_bytes())
    for name in VERIFIERS:
        for file in (NSIS, "skillport_2.0.0_windows_x64.zip"):
            result = subprocess.run([root / name, "--signature", signature, "--config", config,
                                     "--installer", assets / file], capture_output=True, timeout=30)
            if (file == NSIS and result.returncode != 0) or (
                    file != NSIS and (result.returncode == 0 or b"signature verification failed" not in result.stderr)):
                raise ValueError(f"{name}: unexpected verification result on {file}")
        print(name, "accepted NSIS and rejected substituted bytes")
    return payloads


def snapshot(db):
    rows = db.execute("SELECT uid FROM skills WHERE name = 'skillport-lab-124' AND is_central = 1").fetchall()
    if len(rows) != 1 or not rows[0][0] or db.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
        raise ValueError("missing or ambiguous Central lab skill, or database check failed")
    fields = {"central_uid": rows[0][0]}
    for key in PREFS:
        item = db.execute("SELECT value FROM settings WHERE key = ?", (key,)).fetchone()
        if not item or not item[0]:
            raise ValueError(f"missing bridge value for {key}")
        fields[key] = item[0]
    return {key: hashlib.sha256(value.encode()).hexdigest() for key, value in fields.items()}


def compare(root):
    receipts = []
    for phase in ("before", "after"):
        path = root / (phase+".sqlite")
        if path.resolve(strict=True) != path or path.stat().st_nlink != 1:
            raise ValueError("expected standalone offline copy")
        with closing(sqlite3.connect(path.as_uri()+"?mode=ro&immutable=1", uri=True)) as db:
            receipts.append(snapshot(db))
    changed = [key for key in receipts[0] if receipts[0][key] != receipts[1][key]]
    if changed:
        raise ValueError("changed fields: "+", ".join(changed))
    print("SQLite quick_check, Central UID and five bridge values match")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["seal", "verify", "serve", "compare"])
    parser.add_argument("--kit", type=Path, default=Path(__file__).parent)
    parser.add_argument("--disposable-machine", action="store_true")
    args = parser.parse_args()
    if args.action in ("serve", "compare") and not args.disposable_machine:
        parser.error("requires a disposable environment with --disposable-machine")
    root = args.kit.resolve(strict=True)
    if args.action == "compare":
        return compare(root)
    manifest = root / "sha256.json"
    hashes = inventory(root)
    if args.action == "seal":
        # Builder only. Never replace a previous receipt on a test machine.
        with manifest.open("x", encoding="ascii") as f:
            json.dump(hashes, f, indent=2)
        print("Inventory written. Verify the trusted kit before transfer.")
        return
    if hashes != json.loads(manifest.read_bytes()):
        raise ValueError("kit changed")
    payloads = verify(root)
    with server(payloads) as httpd:
        check(httpd, payloads)
        print("Loopback checks passed", BASE, flush=True)
        if args.action == "serve":
            print("Ctrl+C to stop", flush=True)
            try:
                threading.Event().wait()
            except KeyboardInterrupt:
                pass


if __name__ == "__main__":
    main()
