"""BengkelPay escrow order service.

Small dependency-free JSON API over SQLite that records escrow orders and
serves the web interface. The Soroban contract remains the source of truth
for money; this service only stores order metadata for the workshop UI.
"""

import base64
import json
import os
import re
import sqlite3
import sys
import time
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
WEB_DIR = os.path.join(os.path.dirname(BASE_DIR), "web")
DB_PATH = os.environ.get("BENGKELPAY_DB", os.path.join(BASE_DIR, "bengkelpay.db"))
CONTRACT_ID = os.environ.get(
    "BENGKELPAY_CONTRACT",
    "CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB",
)
NETWORK = "testnet"
EXPLORER = f"https://stellar.expert/explorer/{NETWORK}/contract/{CONTRACT_ID}"

ADDRESS_RE = re.compile(r"^(G|C)[A-Z2-7]{55}$")
HASH_RE = re.compile(r"^[0-9a-f]{64}$")

REQUIRED_FIELDS = ("buyer", "seller", "arbiter", "amount", "deadline", "code_hash")
STATUSES = ("pending", "funded", "released", "refunded", "disputed", "resolved", "cancelled")

# Transisi status yang sah. Status akhir tidak punya kelanjutan.
ALLOWED_TRANSITIONS = {
    "pending": {"funded", "cancelled"},
    "funded": {"released", "refunded", "disputed"},
    "disputed": {"resolved", "refunded"},
    "released": set(),
    "refunded": set(),
    "resolved": set(),
    "cancelled": set(),
}


def crc16_xmodem(data: bytes) -> int:
    crc = 0
    for byte in data:
        crc ^= byte << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else crc << 1
            crc &= 0xFFFF
    return crc


def is_valid_strkey(address: str, kind: str) -> bool:
    """Full StrKey check: base32 payload, version byte and CRC16-XModem checksum.

    kind 'G' = account (ed25519 public key, version 6<<3), 'C' = contract (2<<3).
    """
    if not isinstance(address, str) or not ADDRESS_RE.match(address):
        return False
    expected_version = {"G": 6 << 3, "C": 2 << 3}[kind]
    if address[0] != kind:
        return False
    try:
        raw = base64.b32decode(address, casefold=False)
    except Exception:
        return False
    if len(raw) != 35:
        return False
    payload, checksum = raw[:-2], raw[-2:]
    if payload[0] != expected_version:
        return False
    expected = crc16_xmodem(payload).to_bytes(2, "little")
    return checksum == expected



def connect(db_path=None):
    conn = sqlite3.connect(db_path or DB_PATH)
    conn.row_factory = sqlite3.Row
    return conn


def init_db(conn):
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS orders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            buyer TEXT NOT NULL,
            seller TEXT NOT NULL,
            arbiter TEXT NOT NULL,
            amount INTEGER NOT NULL,
            deadline INTEGER NOT NULL,
            code_hash TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending',
            created_at TEXT NOT NULL
        )
        """
    )
    conn.commit()


def validate_order(payload):
    """Returns (clean, errors). clean is a dict of normalized fields."""
    errors = []
    clean = {}
    if not isinstance(payload, dict):
        return None, ["body must be a JSON object"]
    for field in REQUIRED_FIELDS:
        if field not in payload:
            errors.append(f"missing field: {field}")
    for field in ("buyer", "seller", "arbiter"):
        value = payload.get(field)
        if value is None:
            continue
        if not isinstance(value, str):
            errors.append(f"{field} must be a Stellar account address (G...)")
        elif not ADDRESS_RE.match(value):
            errors.append(f"{field} must be a Stellar account address (G...)")
        elif not value.startswith("G"):
            errors.append(f"{field} must be a Stellar account address (G...), not a contract")
        elif not is_valid_strkey(value, "G"):
            errors.append(f"{field} is not a valid Stellar address (checksum)")
        else:
            clean[field] = value
    amount = payload.get("amount")
    if amount is not None:
        if isinstance(amount, bool) or not isinstance(amount, int) or amount <= 0:
            errors.append("amount must be a positive integer (stroops)")
        else:
            clean["amount"] = amount
    deadline = payload.get("deadline")
    if deadline is not None:
        if isinstance(deadline, bool) or not isinstance(deadline, int) or deadline <= 0:
            errors.append("deadline must be a positive unix timestamp")
        elif deadline <= int(time.time()):
            errors.append("deadline must be in the future")
        else:
            clean["deadline"] = deadline
    code_hash = payload.get("code_hash")
    if code_hash is not None:
        if not (isinstance(code_hash, str) and HASH_RE.match(code_hash)):
            errors.append("code_hash must be 64 lowercase hex chars (sha256)")
        else:
            clean["code_hash"] = code_hash
    if not errors:
        parties = {clean["buyer"], clean["seller"], clean["arbiter"]}
        if len(parties) != 3:
            errors.append("buyer, seller and arbiter must be distinct")
    return clean, errors


def order_to_dict(row):
    return {
        "id": row["id"],
        "buyer": row["buyer"],
        "seller": row["seller"],
        "arbiter": row["arbiter"],
        "amount": row["amount"],
        "deadline": row["deadline"],
        "code_hash": row["code_hash"],
        "status": row["status"],
        "created_at": row["created_at"],
    }


class BengkelPayServer(ThreadingHTTPServer):
    db_path: str = DB_PATH


class Handler(BaseHTTPRequestHandler):
    server_version = "BengkelPay/0.1"

    @property
    def db_path(self):
        return self.server.db_path

    # -- helpers -----------------------------------------------------------
    def send_json(self, status, data):
        body = json.dumps(data).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def read_json(self):
        length = int(self.headers.get("Content-Length") or 0)
        if length <= 0 or length > 64 * 1024:
            return None
        try:
            return json.loads(self.rfile.read(length))
        except json.JSONDecodeError:
            return None

    def serve_static(self, path):
        if path == "/":
            path = "/index.html"
        safe = os.path.normpath(path).lstrip(os.sep)
        if safe.startswith(".."):
            self.send_json(400, {"error": "bad path"})
            return
        full = os.path.join(WEB_DIR, safe)
        if not os.path.isfile(full):
            self.send_json(404, {"error": "not found"})
            return
        ext = os.path.splitext(full)[1]
        types = {
            ".html": "text/html; charset=utf-8",
            ".js": "text/javascript; charset=utf-8",
            ".css": "text/css; charset=utf-8",
            ".svg": "image/svg+xml",
            ".png": "image/png",
        }
        with open(full, "rb") as fh:
            body = fh.read()
        self.send_response(200)
        self.send_header("Content-Type", types.get(ext, "application/octet-stream"))
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    # -- routes ------------------------------------------------------------
    def do_GET(self):
        path = urlparse(self.path).path
        if path == "/api/health":
            self.send_json(200, {"ok": True, "network": NETWORK, "contract": CONTRACT_ID})
        elif path == "/api/config":
            self.send_json(
                200,
                {"network": NETWORK, "contract": CONTRACT_ID, "explorer": EXPLORER},
            )
        elif path == "/api/orders":
            conn = connect(self.db_path)
            try:
                rows = conn.execute("SELECT * FROM orders ORDER BY id DESC").fetchall()
                self.send_json(200, {"orders": [order_to_dict(r) for r in rows]})
            finally:
                conn.close()
        elif re.fullmatch(r"/api/orders/\d+", path):
            order_id = int(path.rsplit("/", 1)[1])
            conn = connect(self.db_path)
            try:
                row = conn.execute("SELECT * FROM orders WHERE id = ?", (order_id,)).fetchone()
                if row is None:
                    self.send_json(404, {"error": "order not found"})
                else:
                    self.send_json(200, order_to_dict(row))
            finally:
                conn.close()
        elif path.startswith("/api/"):
            self.send_json(404, {"error": "unknown endpoint"})
        else:
            self.serve_static(path)

    def do_POST(self):
        path = urlparse(self.path).path
        if path != "/api/orders":
            self.send_json(404, {"error": "unknown endpoint"})
            return
        payload = self.read_json()
        if payload is None:
            self.send_json(400, {"error": "invalid JSON body"})
            return
        clean, errors = validate_order(payload)
        if errors:
            self.send_json(422, {"errors": errors})
            return
        conn = connect(self.db_path)
        try:
            cursor = conn.execute(
                "INSERT INTO orders (buyer, seller, arbiter, amount, deadline, code_hash, created_at) "
                "VALUES (?, ?, ?, ?, ?, ?, ?)",
                (
                    clean["buyer"],
                    clean["seller"],
                    clean["arbiter"],
                    clean["amount"],
                    clean["deadline"],
                    clean["code_hash"],
                    datetime.now(timezone.utc).isoformat(),
                ),
            )
            conn.commit()
            row = conn.execute(
                "SELECT * FROM orders WHERE id = ?", (cursor.lastrowid,)
            ).fetchone()
            self.send_json(201, order_to_dict(row))
        finally:
            conn.close()

    def do_PATCH(self):
        path = urlparse(self.path).path
        match = re.fullmatch(r"/api/orders/(\d+)/status", path)
        if not match:
            self.send_json(404, {"error": "unknown endpoint"})
            return
        order_id = int(match.group(1))
        payload = self.read_json()
        status = payload.get("status") if isinstance(payload, dict) else None
        if status not in STATUSES:
            self.send_json(422, {"error": f"status must be one of {', '.join(STATUSES)}"})
            return
        conn = connect(self.db_path)
        try:
            row = conn.execute("SELECT * FROM orders WHERE id = ?", (order_id,)).fetchone()
            if row is None:
                self.send_json(404, {"error": "order not found"})
                return
            allowed = ALLOWED_TRANSITIONS.get(row["status"], set())
            if status not in allowed:
                self.send_json(
                    422,
                    {
                        "error": f"invalid transition {row['status']} -> {status}",
                        "allowed": sorted(allowed),
                    },
                )
                return
            conn.execute("UPDATE orders SET status = ? WHERE id = ?", (status, order_id))
            conn.commit()
            row = conn.execute("SELECT * FROM orders WHERE id = ?", (order_id,)).fetchone()
            self.send_json(200, order_to_dict(row))
        finally:
            conn.close()

    def log_message(self, format, *args):
        if os.environ.get("BENGKELPAY_QUIET") != "1":
            super().log_message(format, *args)


def make_server(host="127.0.0.1", port=8000, db_path=None):
    server = BengkelPayServer((host, port), Handler)
    server.db_path = db_path or DB_PATH
    conn = connect(server.db_path)
    init_db(conn)
    conn.close()
    return server


def main():
    port = int(os.environ.get("PORT", "8000"))
    server = make_server(port=port)
    print(f"BengkelPay service on http://127.0.0.1:{server.server_port}")
    print(f"Contract {CONTRACT_ID} ({NETWORK})")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    sys.exit(main())
