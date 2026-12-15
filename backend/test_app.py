"""End-to-end tests for the BengkelPay order service.

Each test class starts the real HTTP server on a free port with a temporary
SQLite database, then talks to it over HTTP exactly like the browser does.
"""

import json
import os
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from app import is_valid_strkey, make_server  # noqa: E402

# Alamat dengan checksum StrKey (CRC16-XModem) benar, dibuat dengan kode sendiri.
BUYER = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H"
SELLER = "GABAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEJXA"
ARBITER = "GABQGAYDAMBQGAYDAMBQGAYDAMBQGAYDAMBQGAYDAMBQGAYDAMBQHGPC"
FUTURE = int(time.time()) + 86400
CODE_HASH = "ab" * 32


class ServiceTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.db_path = os.path.join(cls.tmp.name, "test.db")
        cls.server = make_server(port=0, db_path=cls.db_path)
        cls.base = f"http://127.0.0.1:{cls.server.server_port}"
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()
        cls.tmp.cleanup()

    def request(self, method, path, payload=None):
        data = None if payload is None else json.dumps(payload).encode()
        req = urllib.request.Request(
            self.base + path,
            data=data,
            method=method,
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(req, timeout=5) as res:
                return res.status, json.loads(res.read())
        except urllib.error.HTTPError as err:
            return err.code, json.loads(err.read())

    def valid_order(self, **overrides):
        order = {
            "buyer": BUYER,
            "seller": SELLER,
            "arbiter": ARBITER,
            "amount": 5000000,
            "deadline": FUTURE,
            "code_hash": CODE_HASH,
        }
        order.update(overrides)
        return order

    # -- tests -------------------------------------------------------------
    def test_health_and_config_expose_contract(self):
        status, body = self.request("GET", "/api/health")
        self.assertEqual(status, 200)
        self.assertTrue(body["ok"])
        self.assertEqual(body["network"], "testnet")
        self.assertTrue(body["contract"].startswith("C"))
        status, body = self.request("GET", "/api/config")
        self.assertEqual(status, 200)
        self.assertIn(body["contract"], body["explorer"])

    def test_create_and_fetch_order(self):
        status, body = self.request("POST", "/api/orders", self.valid_order())
        self.assertEqual(status, 201, body)
        order_id = body["id"]
        self.assertEqual(body["status"], "pending")
        self.assertEqual(body["buyer"], BUYER)

        status, fetched = self.request("GET", f"/api/orders/{order_id}")
        self.assertEqual(status, 200)
        self.assertEqual(fetched["id"], order_id)
        self.assertEqual(fetched["amount"], 5000000)

        status, listing = self.request("GET", "/api/orders")
        self.assertEqual(status, 200)
        self.assertGreaterEqual(len(listing["orders"]), 1)
        self.assertIn(order_id, [o["id"] for o in listing["orders"]])

    def test_rejects_bad_payloads(self):
        cases = [
            (self.valid_order(amount=0), "amount must be a positive integer (stroops)"),
            (self.valid_order(amount=-5), "amount must be a positive integer (stroops)"),
            (self.valid_order(amount="500"), "amount must be a positive integer (stroops)"),
            (self.valid_order(deadline="besok"), "deadline must be a positive unix timestamp"),
            (self.valid_order(code_hash="xyz"), "code_hash must be 64 lowercase hex chars (sha256)"),
            (self.valid_order(buyer="bukan-alamat"), "buyer must be a Stellar account address (G...)"),
        ]
        for payload, expected in cases:
            status, body = self.request("POST", "/api/orders", payload)
            self.assertEqual(status, 422, body)
            self.assertTrue(
                any(expected in e for e in body["errors"]),
                f"expected {expected!r} in {body['errors']}",
            )

    def test_rejects_past_deadline(self):
        status, body = self.request("POST", "/api/orders", self.valid_order(deadline=1))
        self.assertEqual(status, 422, body)
        self.assertIn("deadline must be in the future", body["errors"])

    def test_rejects_bad_checksum_address(self):
        fake = "G" + "A" * 55  # bentuk benar, checksum StrKey salah
        self.assertFalse(is_valid_strkey(fake, "G"))
        status, body = self.request("POST", "/api/orders", self.valid_order(buyer=fake))
        self.assertEqual(status, 422, body)
        self.assertIn("buyer is not a valid Stellar address (checksum)", body["errors"])

    def test_strkey_accepts_valid_account_and_contract(self):
        self.assertTrue(is_valid_strkey(BUYER, "G"))
        contract = "CAEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQTD2L"
        self.assertTrue(is_valid_strkey(contract, "C"))
        self.assertFalse(is_valid_strkey(contract[:-1] + "A", "C"))

    def test_rejects_contract_address_as_party(self):
        contract = "CAEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQTD2L"
        self.assertTrue(is_valid_strkey(contract, "C"))
        status, body = self.request("POST", "/api/orders", self.valid_order(buyer=contract))
        self.assertEqual(status, 422, body)
        self.assertIn(
            "buyer must be a Stellar account address (G...), not a contract", body["errors"]
        )

    def test_rejects_same_parties(self):
        status, body = self.request(
            "POST", "/api/orders", self.valid_order(arbiter=BUYER)
        )
        self.assertEqual(status, 422)
        self.assertIn("buyer, seller and arbiter must be distinct", body["errors"])

    def test_rejects_missing_fields(self):
        status, body = self.request("POST", "/api/orders", {"buyer": BUYER})
        self.assertEqual(status, 422)
        self.assertTrue(any("missing field: seller" in e for e in body["errors"]))

    def test_rejects_invalid_json(self):
        req = urllib.request.Request(
            self.base + "/api/orders",
            data=b"{not json",
            method="POST",
            headers={"Content-Type": "application/json"},
        )
        try:
            urllib.request.urlopen(req, timeout=5)
            self.fail("expected HTTPError")
        except urllib.error.HTTPError as err:
            self.assertEqual(err.code, 400)

    def test_update_status(self):
        status, body = self.request("POST", "/api/orders", self.valid_order())
        order_id = body["id"]
        status, body = self.request(
            "PATCH", f"/api/orders/{order_id}/status", {"status": "funded"}
        )
        self.assertEqual(status, 200)
        self.assertEqual(body["status"], "funded")

        status, body = self.request(
            "PATCH", f"/api/orders/{order_id}/status", {"status": "ngawur"}
        )
        self.assertEqual(status, 422)

        status, body = self.request(
            "PATCH", "/api/orders/999999/status", {"status": "funded"}
        )
        self.assertEqual(status, 404)

    def test_status_transitions_are_guarded(self):
        status, body = self.request("POST", "/api/orders", self.valid_order())
        order_id = body["id"]
        path = f"/api/orders/{order_id}/status"

        # pending tidak boleh melompat ke released, dan tidak boleh mundur.
        status, body = self.request("PATCH", path, {"status": "released"})
        self.assertEqual(status, 422)
        self.assertIn("pending -> released", body["error"])
        self.assertEqual(body["allowed"], ["cancelled", "funded"])

        status, body = self.request("PATCH", path, {"status": "funded"})
        self.assertEqual(status, 200)

        status, body = self.request("PATCH", path, {"status": "pending"})
        self.assertEqual(status, 422)

        status, body = self.request("PATCH", path, {"status": "disputed"})
        self.assertEqual(status, 200)

        status, body = self.request("PATCH", path, {"status": "resolved"})
        self.assertEqual(status, 200)

        # Status akhir terkunci.
        status, body = self.request("PATCH", path, {"status": "funded"})
        self.assertEqual(status, 422)
        self.assertEqual(body["allowed"], [])

    def test_unknown_order_and_endpoint(self):
        status, _ = self.request("GET", "/api/orders/999999")
        self.assertEqual(status, 404)
        status, _ = self.request("GET", "/api/nope")
        self.assertEqual(status, 404)

    def test_serves_web_index(self):
        req = urllib.request.Request(self.base + "/")
        with urllib.request.urlopen(req, timeout=5) as res:
            body = res.read().decode()
        self.assertEqual(res.status, 200)
        self.assertIn("BengkelPay", body)

    def test_path_traversal_blocked(self):
        req = urllib.request.Request(self.base + "/../backend/app.py")
        try:
            with urllib.request.urlopen(req, timeout=5) as res:
                self.fail(f"expected 404/400, got {res.status}")
        except urllib.error.HTTPError as err:
            self.assertIn(err.code, (400, 404))


if __name__ == "__main__":
    unittest.main(verbosity=2)
