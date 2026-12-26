import unittest

from check_deps import violations


class ViolationsTest(unittest.TestCase):
    def test_lower_layers_are_allowed(self):
        self.assertEqual(violations([("im-chat", "im-store")]), [])
        self.assertEqual(violations([("im-engine", "im-chat")]), [])
        self.assertEqual(violations([("im-crypto", "im-model")]), [])
        self.assertEqual(violations([("im-store", "rusqlite")]), [])
        self.assertEqual(violations([("im-bridge", "cxx")]), [])

    def test_same_layer_is_rejected(self):
        self.assertIn("im-chat -> im-contacts", violations([("im-chat", "im-contacts")])[0])
        self.assertIn("im-model -> im-crypto", violations([("im-model", "im-crypto")])[0])

    def test_higher_layer_is_rejected(self):
        self.assertIn("im-store -> im-chat", violations([("im-store", "im-chat")])[0])

    def test_only_the_bridge_may_use_cxx(self):
        self.assertIn("im-engine -> cxx", violations([("im-engine", "cxx")])[0])

    def test_the_test_server_never_ships(self):
        self.assertIn("only for tests", violations([("im-engine", "im-testserver")])[0])
        self.assertEqual(violations([("im-testserver", "im-crypto")]), [])

    def test_unlisted_module_is_rejected(self):
        self.assertIn("im-new", violations([("im-new", "im-model")])[0])
        self.assertIn("im-new", violations([("im-chat", "im-new")])[0])


if __name__ == "__main__":
    unittest.main()
