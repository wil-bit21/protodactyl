import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
NAME = "protodactyl.exe" if os.name == "nt" else "protodactyl"
TASK = json.loads((HERE / "tasks.json").read_text(encoding="utf-8"))
SHOT = "The command `shot <page.html> <out.png>` takes a phone-size picture of a page; look at the result before you finish."
ALLOWED = ["Read", "Write", "Edit", "Glob", "Grep", "Skill", "Bash(shot:*)", "Bash(protodactyl:*)", "Bash(ls:*)", "Bash(cat:*)", "Bash(mkdir:*)", "Bash(sed:*)", "Bash(grep:*)", "Bash(head:*)", "Bash(echo:*)", "Bash(node:*)", "Bash(cd:*)", "Bash(rm ops.json)"]
COUNTS = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"]


def steps(arm):
    if arm == "direct":
        yield "first version", f"{TASK['brief']}\n\nBuild this app now in the current folder. {TASK['deliver']} {SHOT}"
        for number, change in enumerate(TASK["revisions"], 1):
            yield f"revision {number}", f"{change}\n\nChange the app. {SHOT}"
        return
    yield "first version", f"{TASK['brief']}\n\nMock up these screens with Protodactyl in the current folder. Do not build the app yet and do not start the server. Look at the renders before you finish."
    for number, change in enumerate(TASK["revisions"], 1):
        yield f"revision {number}", f"{change}\n\nChange the mockup only. Look at the renders of what changed."
    yield "build", f"The mockup is approved. Build the app from it in the current folder. {TASK['deliver']} Check every screen with protodactyl compare. {SHOT}"


def ask(prompt, folder, env, args, arm, session, cap):
    command = [shutil.which("claude") or "claude", "-p", "--output-format", "json", "--model", args.model, "--effort", args.effort, "--permission-mode", "dontAsk"]
    command += ["--setting-sources", "project", "--strict-mcp-config", "--max-budget-usd", f"{cap:.2f}", "--allowedTools", ",".join(ALLOWED)]
    if arm == "mockup":
        command += ["--plugin-dir", str(ROOT / "skills")]
    if session:
        command += ["--resume", session]
    started = time.perf_counter()
    done = subprocess.run(command, cwd=folder, env=env, input=prompt, capture_output=True, text=True, encoding="utf-8")
    seconds = time.perf_counter() - started
    try:
        reply = json.loads(done.stdout)
    except json.JSONDecodeError:
        return None, seconds, (done.stderr or done.stdout)[-2000:]
    return reply, seconds, None


def run(arm, number, args, out):
    folder = Path(tempfile.mkdtemp(prefix=f"protodactyl-ab-{arm}-"))
    tools = Path(tempfile.mkdtemp(prefix="protodactyl-ab-bin-"))
    shot = HERE / "shot.mjs"
    if os.name == "nt":
        (tools / "shot.cmd").write_text(f'@node "{shot}" %*\r\n')
    (tools / "shot").write_text(f'#!/bin/sh\nexec node "{shot.as_posix()}" "$@"\n', newline="\n")
    (tools / "shot").chmod(0o755)
    shutil.copy2(args.binary, tools / NAME)
    env = {key: value for key, value in os.environ.items() if not key.startswith(("CLAUDE", "ORCA", "AI_AGENT"))}
    env["PATH"] = str(tools) + os.pathsep + env["PATH"]
    session, rows, left, error = None, [], args.cap, None
    for name, prompt in steps(arm):
        reply, seconds, error = ask(prompt, folder, env, args, arm, session, left)
        if error:
            break
        session = reply["session_id"]
        spent = sum(row["cost_usd"] for row in rows)
        rows.append({"step": name, "seconds": round(seconds, 1), "cost_usd": round(reply["total_cost_usd"] - spent, 6), "turns": reply["num_turns"], "usage": {key: reply["usage"].get(key, 0) for key in COUNTS}, "tokens": sum(reply["usage"].get(key, 0) for key in COUNTS), "denied": len(reply.get("permission_denials", [])), "result": reply.get("subtype")})
        left = args.cap - sum(row["cost_usd"] for row in rows)
        print(f"{arm} {number} {name}: {seconds:.0f} s, ${rows[-1]['cost_usd']:.3f}, {reply['num_turns']} turns, {reply.get('subtype')}", flush=True)
        if reply.get("is_error") or left <= 0.02:
            error = f"stopped at '{name}': {reply.get('subtype')}"
            break
    checked = subprocess.run(["node", str(HERE / "check.mjs"), str(folder)], capture_output=True, text=True, encoding="utf-8")
    checks = json.loads(checked.stdout) if checked.returncode == 0 else {}
    kept = out / f"{arm}-{number}"
    shutil.copytree(folder, kept, ignore=shutil.ignore_patterns(".protodactyl"), dirs_exist_ok=True)
    shutil.rmtree(folder, ignore_errors=True)
    shutil.rmtree(tools, ignore_errors=True)
    return {"arm": arm, "run": number, "steps": rows, "cost_usd": round(sum(row["cost_usd"] for row in rows), 4), "seconds": round(sum(row["seconds"] for row in rows), 1), "turns": sum(row["turns"] for row in rows), "tokens": sum(row["tokens"] for row in rows), "output_tokens": sum(row["usage"]["output_tokens"] for row in rows), "checks_passed": sum(checks.values()), "checks_total": len(checks), "checks": checks, "error": error}


def show(results):
    print("\n| | Direct, median (range) | Mockup first, median (range) |\n| --- | ---: | ---: |")
    for label, key, form in (("Cost", "cost_usd", "${:.2f}"), ("Time", "seconds", "{:.0f} s"), ("Tokens", "tokens", "{:,.0f}"), ("Turns", "turns", "{:.0f}"), ("Output tokens", "output_tokens", "{:,.0f}"), ("Checks passed", "checks_passed", "{:.0f}")):
        cells = []
        for arm in ("direct", "mockup"):
            values = [row[key] for row in results if row["arm"] == arm]
            cells.append(f"{form.format(statistics.median(values))} ({form.format(min(values))} to {form.format(max(values))})" if values else "no runs")
        print(f"| {label} | {cells[0]} | {cells[1]} |")
    names = []
    for row in results:
        names += [step["step"] for step in row["steps"] if step["step"] not in names]
    print("\n| Step | Direct cost | Direct time | Mockup cost | Mockup time |\n| --- | ---: | ---: | ---: | ---: |")
    for name in names:
        cells = []
        for arm in ("direct", "mockup"):
            found = [step for row in results if row["arm"] == arm for step in row["steps"] if step["step"] == name]
            cells += [f"${statistics.median(step['cost_usd'] for step in found):.2f}", f"{statistics.median(step['seconds'] for step in found):.0f} s"] if found else ["", ""]
        print(f"| {name} | {' | '.join(cells)} |")


def main():
    parser = argparse.ArgumentParser(description="Build the same app twice with Claude Code, once directly and once from a mockup. This spends model usage.")
    parser.add_argument("--runs", type=int, default=3, help="runs for each arm")
    parser.add_argument("--arms", default="direct,mockup")
    parser.add_argument("--cap", type=float, default=2.0, help="most US dollars one run may spend")
    parser.add_argument("--parallel", type=int, default=3)
    parser.add_argument("--model", default="claude-sonnet-5-6")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--binary", default=str(ROOT / "target" / "release" / NAME))
    parser.add_argument("--out", default=str(ROOT / "target" / "benchmark"))
    parser.add_argument("--yes", action="store_true", help="start without asking")
    args = parser.parse_args()
    if not Path(args.binary).is_file():
        sys.exit(f"{args.binary} not found; run: cargo build --release -p protodactyl-cli --locked")
    jobs = [(arm, number) for number in range(1, args.runs + 1) for arm in args.arms.split(",")]
    print(f"{len(jobs)} runs with {args.model} ({args.effort}), at most ${len(jobs) * args.cap:.2f} in total")
    if not args.yes and input("Start? [y/N] ").strip().lower() != "y":
        return
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(args.parallel) as pool:
        results = list(pool.map(lambda job: run(*job, args, out), jobs))
    (out / "results.json").write_text(json.dumps({"model": args.model, "effort": args.effort, "date": time.strftime("%Y-%m-%d"), "results": results}, indent=2) + "\n", encoding="utf-8")
    show(results)


main()
