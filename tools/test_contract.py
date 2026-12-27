import unittest
from pathlib import Path

from contract import index, merged, personal, problems

PLACE = Path("/c")
ENTRY = {"what": "Sends text", "seen": "2026-12-27", "request": {"method": "POST", "path": "/api/message/sms"}}


class Contract(unittest.TestCase):
    def found(self, entry, code):
        entries = {PLACE / "http/chat/message.sms.json": entry}
        return list(problems(entries, code, index(entries, code, PLACE), PLACE))

    def test_a_described_address_is_fine(self):
        self.assertEqual(self.found(ENTRY, {"/api/message/sms": ["crates/a/src/b.rs"]}), [])

    def test_an_address_without_description_is_found(self):
        found = self.found(ENTRY, {"/api/new": ["crates/a/src/b.rs"]})
        self.assertEqual(found, ["/api/new is used in crates/a/src/b.rs but not described"])

    def test_a_missing_purpose_and_an_old_list_are_found(self):
        self.assertIn("does not say what", self.found(ENTRY | {"what": ""}, {})[0])
        entries = {PLACE / "http/chat/message.sms.json": ENTRY}
        self.assertIn("old", list(problems(entries, {}, "", PLACE))[0])

    def test_personal_data_is_found(self):
        self.assertEqual(personal('"7364518290011223344" 45306 "https://s1.zadn.vn/a"'),
                         ["7364518290011223344", "45306", "s1.zadn.vn"])
        self.assertEqual(personal('"1000000000000000012" 1700000000123 1700000215 10002 "https://x.zadn.vn/x.jpg"'), [])

    def test_the_first_sample_wins_and_gaps_are_filled(self):
        self.assertEqual(merged({"a": 1, "b": None}, {"a": 2, "b": 3, "c": 4}), {"a": 1, "b": 3, "c": 4})


if __name__ == "__main__":
    unittest.main()
