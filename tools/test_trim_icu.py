import unittest

from trim_icu import names, unneeded


class TrimIcuTest(unittest.TestCase):
    def test_only_what_qt_asks_for_stays(self):
        listing = "vi.res\nen_GB.res\ncoll/vi.res\ncoll/zh.res\ncoll/ucadata.icu\nzone/en.res\nzoneinfo64.res\n" \
                  "translit/root.res\nibm-943_P15A-2003.cnv\nbrkitr/thaidict.dict\nnfkc_cf.nrm\n"
        self.assertEqual(unneeded(names(listing)), ["en_GB.res", "coll/zh.res", "translit/root.res", "ibm-943_P15A-2003.cnv",
                                                    "brkitr/thaidict.dict"])


if __name__ == "__main__":
    unittest.main()
