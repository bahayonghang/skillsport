import json
import unittest
import sqlite3
from contextlib import closing

import offline_upgrade as lab


class Loopback(unittest.TestCase):
    def test_only_compare_lab_skill_and_five_preferences(self):
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("CREATE TABLE settings(key,value); CREATE TABLE skills(uid,name,is_central);"
                             "INSERT INTO skills VALUES ('stable','skillport-lab-124',1);"
                             "INSERT INTO settings VALUES ('other','unrelated');")
            with self.assertRaises(ValueError):
                lab.snapshot(db)
            db.executemany("INSERT INTO settings VALUES (?,?)", [(k, "test") for k in lab.PREFS])
            before = lab.snapshot(db)
            self.assertNotIn("unrelated", str(before))
            db.execute("UPDATE skills SET uid='changed'")
            self.assertNotEqual(before, lab.snapshot(db))

    def test_both_updater_targets_share_the_signed_nsis(self):
        info = dict(version="2.0.0", platforms={name: dict(signature="proof",
                    url="https://example.invalid/"+lab.NSIS) for name in lab.TARGETS})
        routes = lab.routes(info, "proof", b"bytes")
        self.assertEqual(set(routes), {"/latest.json", "/"+lab.NSIS})
        result = json.loads(routes["/latest.json"])
        for entry in result["platforms"].values():
            self.assertEqual(entry, dict(signature="proof", url=lab.BASE+"/"+lab.NSIS))
        with self.assertRaises(ValueError):
            lab.routes(info, "wrong", b"bytes")
        del info["platforms"][lab.TARGETS[0]]
        with self.assertRaises(ValueError):
            lab.routes(info, "proof", b"bytes")

    def test_serve_never_exposes_the_kit(self):
        with lab.server({"/latest.json": b"test"}, port=0) as server:
            lab.check(server, {"/latest.json": b"test"})
