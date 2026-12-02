#!/usr/bin/env python3
"""SWE-bench Lite / Verified runner for Ecliven Code.

Produces standard SWE-bench JSONL predictions (`instance_id`,
`model_name_or_path`, `model_patch`) plus per-instance Ecliven JSON
trajectories, ready for `swebench.harness.run_evaluation`.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any


PROMPT_TEMPLATE = """You are solving a real software engineering issue in the repository at the current working directory.

Repository: {repo}
Base commit: {base_commit}

Issue description:
{problem_statement}

Instructions:
- Inspect the relevant files and reproduce the issue if possible.
- Implement a minimal, clean fix directly in the repository files.
- Do not modify or delete unrelated files.
- Run targeted tests to verify your fix before finishing.
"""


def load_instances(
    dataset: str | None,
    split: str,
    dataset_file: Path | None,
) -> list[dict[str, Any]]:
    if dataset_file is not None:
        text = dataset_file.read_text(encoding="utf-8").strip()
        if not text:
            return []
        if text.startswith("["):
            data = json.loads(text)
            if not isinstance(data, list):
                raise ValueError("Dataset JSON file must contain a list of instances")
            return data
        return [json.loads(line) for line in text.splitlines() if line.strip()]

    if not dataset:
        raise ValueError("Provide either --dataset or --dataset-file")
    try:
        from datasets import load_dataset  # type: ignore
    except ImportError as exc:
        raise RuntimeError(
            "Install `datasets` (`pip install datasets`) or pass --dataset-file <path.jsonl>"
        ) from exc
    ds = load_dataset(dataset, split=split)
    return [dict(row) for row in ds]


def load_completed_ids(predictions_path: Path) -> set[str]:
    if not predictions_path.exists():
        return set()
    completed: set[str] = set()
    for line in predictions_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            row = json.loads(line)
            if isinstance(row, dict) and isinstance(row.get("instance_id"), str):
                completed.add(row["instance_id"])
        except json.JSONDecodeError:
            continue
    return completed


def ensure_repo_mirror(repo: str, cache_dir: Path, repo_url_override: str | None = None) -> Path:
    safe_name = repo.replace("/", "__") + ".git"
    mirror = cache_dir / safe_name
    if mirror.exists():
        return mirror
    cache_dir.mkdir(parents=True, exist_ok=True)
    url = repo_url_override or f"https://github.com/{repo}.git"
    subprocess.run(
        ["git", "clone", "--mirror", url, str(mirror)],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    return mirror


def checkout_instance(mirror: Path, base_commit: str, dest: Path) -> None:
    subprocess.run(
        ["git", "clone", "--no-checkout", str(mirror), str(dest)],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    subprocess.run(
        ["git", "-C", str(dest), "checkout", "--force", base_commit],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )


def extract_git_patch(workdir: Path) -> str:
    # Include modified tracked files and newly created source files, excluding .ecliven artifacts.
    subprocess.run(
        ["git", "-C", str(workdir), "add", "-N", "."],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    proc = subprocess.run(
        [
            "git",
            "-C",
            str(workdir),
            "diff",
            "HEAD",
            "--",
            ".",
            ":(exclude).ecliven",
            ":(exclude).ecliven/**",
        ],
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    return proc.stdout


def build_prompt(instance: dict[str, Any], include_hints: bool) -> str:
    prompt = PROMPT_TEMPLATE.format(
        repo=instance.get("repo", ""),
        base_commit=instance.get("base_commit", ""),
        problem_statement=instance.get("problem_statement", "").strip(),
    )
    if include_hints and instance.get("hints_text"):
        prompt += f"\nHints:\n{str(instance['hints_text']).strip()}\n"
    return prompt


def run_instance(
    instance: dict[str, Any],
    *,
    ecliven_bin: str,
    provider: str | None,
    model: str | None,
    sandbox: str,
    max_iterations: int,
    timeout_secs: int,
    include_hints: bool,
    cache_dir: Path,
    trajectories_dir: Path,
    model_label: str,
) -> tuple[dict[str, Any], dict[str, Any]]:
    instance_id = str(instance["instance_id"])
    repo = str(instance["repo"])
    base_commit = str(instance["base_commit"])
    repo_url_override = instance.get("repo_url")

    mirror = ensure_repo_mirror(repo, cache_dir, repo_url_override=repo_url_override)
    trajectories_dir.mkdir(parents=True, exist_ok=True)
    traj_path = trajectories_dir / f"{instance_id}.json"

    started = time.monotonic()
    status = "ok"
    patch = ""
    with tempfile.TemporaryDirectory(prefix=f"ecliven-swe-{instance_id[:24]}-") as tmp:
        workdir = Path(tmp) / "repo"
        checkout_instance(mirror, base_commit, workdir)

        cmd = [
            ecliven_bin,
            "--dir",
            str(workdir),
            "--non-interactive",
            "--sandbox",
            sandbox,
            "--max-iterations",
            str(max_iterations),
            "--trajectory",
            str(traj_path),
            "--prompt",
            build_prompt(instance, include_hints),
        ]
        if provider:
            cmd.extend(["--provider", provider])
        if model:
            cmd.extend(["--model", model])

        try:
            proc = subprocess.run(
                cmd,
                timeout=timeout_secs,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            if proc.returncode != 0:
                status = f"exit_{proc.returncode}"
        except subprocess.TimeoutExpired:
            status = "timeout"

        try:
            patch = extract_git_patch(workdir)
        except subprocess.CalledProcessError:
            patch = ""
            if status == "ok":
                status = "diff_error"

    elapsed = round(time.monotonic() - started, 2)
    prediction = {
        "instance_id": instance_id,
        "model_name_or_path": model_label,
        "model_patch": patch,
    }
    meta = {
        "instance_id": instance_id,
        "status": status,
        "has_patch": bool(patch.strip()),
        "patch_bytes": len(patch.encode("utf-8")),
        "elapsed_secs": elapsed,
        "trajectory": str(traj_path) if traj_path.exists() else None,
    }
    return prediction, meta


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description="Run Ecliven Code on SWE-bench Lite / Verified")
    p.add_argument(
        "--dataset",
        default="princeton-nlp/SWE-bench_Lite",
        help="HuggingFace dataset name (ignored if --dataset-file is passed)",
    )
    p.add_argument("--split", default="test", help="Dataset split (default: test)")
    p.add_argument("--dataset-file", type=Path, help="Local JSON or JSONL file of SWE-bench instances")
    p.add_argument("--predictions-out", type=Path, required=True, help="Output JSONL predictions file")
    p.add_argument(
        "--trajectories-dir",
        type=Path,
        default=Path("trajectories"),
        help="Directory to write per-instance Ecliven JSON trajectories",
    )
    p.add_argument(
        "--cache-dir",
        type=Path,
        default=Path.home() / ".cache" / "ecliven-swebench-repos",
        help="Directory for cached bare git mirrors",
    )
    p.add_argument("--ecliven-bin", default=os.environ.get("ECLIVEN_BIN", "ecliven"))
    p.add_argument("--provider", default=os.environ.get("ECLIVEN_PROVIDER"))
    p.add_argument("--model", default=os.environ.get("ECLIVEN_MODEL"))
    p.add_argument("--sandbox", default="workspace-write")
    p.add_argument("--max-iterations", type=int, default=40)
    p.add_argument("--timeout-secs", type=int, default=900)
    p.add_argument("--offset", type=int, default=0)
    p.add_argument("--limit", type=int, help="Maximum number of instances to run")
    p.add_argument("--instance-ids", help="Comma-separated list of specific instance_ids to run")
    p.add_argument("--resume", action="store_true", help="Skip instance_ids already in --predictions-out")
    p.add_argument("--include-hints", action="store_true", help="Include hints_text (off by default)")
    return p.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if shutil.which(args.ecliven_bin) is None and not Path(args.ecliven_bin).exists():
        print(f"Error: ecliven binary not found: {args.ecliven_bin}", file=sys.stderr)
        return 2

    instances = load_instances(args.dataset, args.split, args.dataset_file)
    if args.instance_ids:
        wanted = {s.strip() for s in args.instance_ids.split(",") if s.strip()}
        instances = [row for row in instances if row.get("instance_id") in wanted]
    if args.offset:
        instances = instances[args.offset :]
    if args.limit is not None:
        instances = instances[: args.limit]

    completed = load_completed_ids(args.predictions_out) if args.resume else set()
    args.predictions_out.parent.mkdir(parents=True, exist_ok=True)

    model_label = f"ecliven-code/{args.model or 'default'}"
    total = len(instances)
    with_patch = 0
    skipped = 0

    mode = "a" if args.resume and args.predictions_out.exists() else "w"
    with args.predictions_out.open(mode, encoding="utf-8") as out:
        for idx, inst in enumerate(instances, start=1):
            iid = str(inst["instance_id"])
            if iid in completed:
                skipped += 1
                print(f"[{idx}/{total}] {iid}: skipped (already completed)")
                continue

            pred, meta = run_instance(
                inst,
                ecliven_bin=args.ecliven_bin,
                provider=args.provider,
                model=args.model,
                sandbox=args.sandbox,
                max_iterations=args.max_iterations,
                timeout_secs=args.timeout_secs,
                include_hints=args.include_hints,
                cache_dir=args.cache_dir,
                trajectories_dir=args.trajectories_dir,
                model_label=model_label,
            )
            out.write(json.dumps(pred, ensure_ascii=False) + "\n")
            out.flush()
            if meta["has_patch"]:
                with_patch += 1
            print(
                f"[{idx}/{total}] {iid}: status={meta['status']} "
                f"patch={meta['patch_bytes']}B elapsed={meta['elapsed_secs']}s"
            )

    ran = total - skipped
    print(f"\nDone: {ran} run ({with_patch} with patch), {skipped} skipped.")
    print("Evaluate with official SWE-bench harness:")
    print(
        f"  python -m swebench.harness.run_evaluation "
        f"--dataset_name {args.dataset} "
        f"--predictions_path {args.predictions_out} "
        f"--max_workers 4 --run_id ecliven-pilot"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
