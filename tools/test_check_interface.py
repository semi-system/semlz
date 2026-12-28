import unittest

from check_interface import problems_in


class Test(unittest.TestCase):
    def test_a_name_alone_is_found(self):
        self.assertEqual(len(problems_in("a.qml", "    contacts.revision;\n    changes; // counts\n    Preferences[choice]; // too\n")), 3)

    def test_what_has_an_effect_is_not(self):
        source = "return;\nbreak;\nupdate();\nlist.stay = false;\n++list.changes;\nreturn contacts.revision >= 0;\n"
        self.assertEqual(problems_in("a.qml", source), [])


if __name__ == "__main__":
    unittest.main()
