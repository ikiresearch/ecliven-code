#!/usr/bin/env python3
"""Unit tests for benchmarks/swebench/run_swebench.py."""

from __future__ import annotations

import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run_swebench  # noqa: E402


class TestRunSwebench(unittest.TestCase):
    def _create_sample_repo(self, root: Path) -> tuple[Path, str]:
        repo = root / "sample-repo"
        repo.mkdir()
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        subprocess.run(["git", "-C", str(repo), "config", "user.email", "test@example.com"], check=True)
        subprocess.run(["git", "-C", str(repo), "config", "user.name", "Test"], check=True)
        (repo / "calc.py").write_text("def add(a, b):\n    return a - b\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
        subprocess.run(["git", "-C", str(repo), "commit", "-qm", "initial"], check=True)
        sha = subprocess.check_output(
            ["git", "-C", str(repo), "rev-parse", "HEAD"], text=True
        ).strip()
        return repo, sha

    def _create_fake_ecliven(self, root: Path) -> Path:
        script = root / "fake-ecliven"
        script.write_text(
            """#!/usr/bin/env python3
import argparse, json
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--dir", required=True)
p.add_argument("--non-interactive", action="store_true")
p.add_argument("--sandbox")
p.add_argument("--max-iterations")
p.add_argument("--trajectory", required=True)
p.add_argument("--prompt", required=True)
p.add_argument("--provider")
p.add_argument("--model")
args = p.parse_args()

target = Path(args.dir) / "calc.py"
target.write_text("def add(a, b):\\n    return a + b\\n", encoding="utf-8")
Path(args.trajectory).write_text(json.dumps({"success": True}), encoding="utf-8")
""",
            encoding="utf-8",
        )
        script.chmod(script.stat().st_mode | stat.S_IXUSR)
        return script

    def test_generates_prediction_patch_and_resumes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, sha = self._create_sample_repo(root)
            fake_bin = self._create_fake_ecliven(root)

            dataset_file = root / "instances.jsonl"
            dataset_file.write_text(
                json.dumps(
                    {
                        "instance_id": "demo__calc-1",
                        "repo": "demo/calc",
                        "repo_url": str(repo),
                        "base_commit": sha,
                        "problem_statement": "add(a, b) subtracts instead of adding",
                    }
                )
                + "\n",
                encoding="utf-8",
            )

            preds = root / "predictions.jsonl"
            trajs = root / "trajs"
            cache = root / "cache"

            rc = run_swebench.main(
                [
                    "--dataset-file",
                    str(dataset_file),
                    "--predictions-out",
                    str(preds),
                    "--trajectories-dir",
                    str(trajs),
                    "--cache-dir",
                    str(cache),
                    "--ecliven-bin",
                    str(fake_bin),
                    "--model",
                    "test-model",
                ]
            )
            self.assertEqual(rc, 0)

            rows = [json.loads(line) for line in preds.read_text(encoding="utf-8").splitlines()]
            self.assertEqual(len(rows), 1)
            self.assertEqual(rows[0]["instance_id"], "demo__calc-1")
            self.assertEqual(rows[0]["model_name_or_path"], "ecliven-code/test-model")
            self.assertIn("-    return a - b", rows[0]["model_patch"])
            self.assertIn("+    return a + b", rows[0]["model_patch"])
            self.assertTrue((trajs / "demo__calc-1.json").exists())

            # Running again with --resume must not duplicate the prediction
            rc2 = run_swebench.main(
                [
                    "--dataset-file",
                    str(dataset_file),
                    "--predictions-out",
                    str(preds),
                    "--trajectories-dir",
                    str(trajs),
                    "--cache-dir",
                    str(cache),
                    "--ecliven-bin",
                    str(fake_bin),
                    "--model",
                    "test-model",
                    "--resume",
                ]
            )
            self.assertEqual(rc2, 0)
            rows_after = [
                json.loads(line) for line in preds.read_text(encoding="utf-8").splitlines()
            ]
            self.assertEqual(len(rows_after), 1)


if __name__ == "__main__":
    unittest.main()
