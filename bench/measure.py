"""Runs the application's benchmark a few times and compares the medians with budgets.json."""

import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TOLERANCE = 1.10


def compare(result, budgets):
    problems = []
    for name, budget in budgets.items():
        value = result.get(name)
        if value is None or value < 0:
            problems.append(f"{name}: not measured")
        elif value > budget * TOLERANCE + 1e-9:
            problems.append(f"{name}: {value:g} is over the budget of {budget:g}")
    return problems


def median_of(runs):
    return {name: statistics.median(run[name] for run in runs) for name in runs[0]}


def run_once(binary, conversations, messages):
    with tempfile.TemporaryDirectory() as folder:
        output = Path(folder, "result.json")
        env = dict(os.environ, BENCH_STARTED_NS=str(time.monotonic_ns()))
        subprocess.run(
            [binary, "--demo", f"{conversations},{messages}", "--bench", str(output)],
            check=True, env=env, timeout=90,
        )
        return json.loads(output.read_text())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--conversations", type=int, default=1000)
    parser.add_argument("--messages", type=int, default=10000)
    options = parser.parse_args()

    runs = [run_once(options.binary, options.conversations, options.messages)
            for _ in range(options.runs)]
    result = median_of(runs)
    Path(options.out).write_text(json.dumps({"median": result, "runs": runs}, indent=2) + "\n")

    budgets = json.loads(Path(__file__).with_name("budgets.json").read_text())
    for name, value in result.items():
        budget = f"  (budget {budgets[name]:g})" if name in budgets else ""
        print(f"{name:24}{value:10.2f}{budget}")
    problems = compare(result, budgets)
    print("\n".join(problems) or "within budget")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
