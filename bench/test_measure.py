import unittest

from measure import compare, median_of

BUDGETS = {"private_mb_active": 150, "startup_ms": 1000}


class CompareTest(unittest.TestCase):
    def test_within_budget_passes(self):
        self.assertEqual(compare({"private_mb_active": 150, "startup_ms": 1}, BUDGETS), [])

    def test_ten_percent_over_is_tolerated(self):
        self.assertEqual(compare({"private_mb_active": 165, "startup_ms": 1100}, BUDGETS), [])

    def test_eleven_percent_over_names_the_figure(self):
        problems = compare({"private_mb_active": 166.5, "startup_ms": 1}, BUDGETS)
        self.assertEqual(len(problems), 1)
        self.assertIn("private_mb_active", problems[0])

    def test_missing_or_invalid_figure_is_a_problem(self):
        self.assertIn("startup_ms", compare({"private_mb_active": 1}, BUDGETS)[0])
        self.assertIn("startup_ms", compare({"private_mb_active": 1, "startup_ms": None}, BUDGETS)[0])
        self.assertIn("startup_ms", compare({"private_mb_active": 1, "startup_ms": -1}, BUDGETS)[0])

    def test_median_is_taken_per_figure(self):
        runs = [{"a": 1, "b": 30}, {"a": 9, "b": 10}, {"a": 2, "b": 20}]
        self.assertEqual(median_of(runs), {"a": 2, "b": 20})


if __name__ == "__main__":
    unittest.main()
