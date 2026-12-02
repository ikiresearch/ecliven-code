# SWE-bench Lite / Verified adapter for Ecliven Code

Runs Ecliven Code in unattended mode (`--non-interactive`) across SWE-bench instances, capturing a standard `predictions.jsonl` file and per-instance JSON trajectories.

## Prerequisites

- `ecliven` binary in `PATH` (or set `--ecliven-bin /path/to/ecliven`)
- `git` and Python 3.10+
- Optional for loading datasets directly from HuggingFace: `pip install datasets`
- For official Docker grading: `pip install swebench` (requires Docker)

## 1. Run a 20-instance pilot on SWE-bench Lite

```bash
python3 benchmarks/swebench/run_swebench.py \
  --dataset princeton-nlp/SWE-bench_Lite \
  --split test \
  --limit 20 \
  --provider <provider> \
  --model <model> \
  --max-iterations 40 \
  --predictions-out runs/lite-pilot/predictions.jsonl \
  --trajectories-dir runs/lite-pilot/trajectories \
  --resume
```

For SWE-bench Verified, change `--dataset` to `princeton-nlp/SWE-bench_Verified`.

## 2. Grade predictions with the official SWE-bench harness

```bash
python3 -m swebench.harness.run_evaluation \
  --dataset_name princeton-nlp/SWE-bench_Lite \
  --predictions_path runs/lite-pilot/predictions.jsonl \
  --max_workers 4 \
  --run_id ecliven-lite-pilot
```

## 3. Leaderboard submission checklist

Before submitting results to SWE-bench Verified:
- Run all 500 instances with `--include-hints` **disabled** (default).
- Keep the generated `predictions.jsonl`, `trajectories/` directory, and the official `run_evaluation` logs together.
- Verify no instance had empty patches due to missing credentials, timeouts, or sandbox restrictions.
