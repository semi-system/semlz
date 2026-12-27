import unittest

from languages import check_files, check_sources


def language(code, **texts):
    return {"code": code, "name": code, "texts": {key.replace("_", "."): text for key, text in texts.items()}}


class LanguagesTest(unittest.TestCase):
    def test_every_language_has_every_text(self):
        en = language("en", a_b="Hello {name}", a_c="x")
        self.assertEqual(check_files({"en": en, "vi": language("vi", a_b="Chào {name}", a_c="y")}), [])
        problems = check_files({"en": en, "vi": language("vi", a_b="Chào", a_d="<b>")})
        self.assertEqual(
            sorted(problems),
            ["vi: a.b has other values in braces than en", "vi: a.c is missing", "vi: a.d is not in en"],
        )

    def test_texts_in_the_code_are_found(self):
        keys = {"a.b", "n.one", "n.other", "f.x", "f.y"}
        good = 'text: Words.of(busy ? "a.b" : "n", { count: 2 })\nwords(u"f."_s + format)'
        self.assertEqual(check_sources({"x.qml": good}, keys), [])
        bad = 'text: "Close"\nname: "chữ"\ntext: Words.of("a.wrong") // "chữ"'
        problems = check_sources({"x.qml": bad}, {"a.b"})
        self.assertEqual([problem.split(": ")[0] for problem in problems], ["x.qml:1", "x.qml:2", "x.qml:3", "en"])


if __name__ == "__main__":
    unittest.main()
