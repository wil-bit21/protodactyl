import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAME = "protodactyl.exe" if os.name == "nt" else "protodactyl"


def timed(command, cwd, runs, allowed=(0,), before=None):
    samples = []
    for index in range(runs + 1):
        if before:
            before()
        started = time.perf_counter()
        done = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8")
        elapsed = (time.perf_counter() - started) * 1000
        if done.returncode not in allowed:
            sys.exit(f"{' '.join(map(str, command))} failed ({done.returncode}): {done.stderr or done.stdout}")
        if index:
            samples.append(elapsed)
    return {"median_ms": round(statistics.median(samples), 1), "min_ms": round(min(samples), 1), "max_ms": round(max(samples), 1), "runs": runs}


def output(command, cwd):
    return subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8", check=True).stdout


def size(*paths):
    return sum(len(Path(path).read_text(encoding="utf-8")) for path in paths)


def main():
    parser = argparse.ArgumentParser(description="Time the Protodactyl CLI and measure how much text an agent reads and writes. Uses no model.")
    parser.add_argument("--binary", default=str(ROOT / "target" / "release" / NAME))
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--out", help="also write the results as JSON")
    args = parser.parse_args()
    binary = str(Path(args.binary).resolve())
    if not Path(binary).is_file():
        sys.exit(f"{binary} not found; run: cargo build --release -p protodactyl-cli --locked")

    work = Path(tempfile.mkdtemp(prefix="protodactyl-bench-"))
    try:
        web = work / "web"
        shutil.copytree(ROOT / "examples" / "web", web, ignore=shutil.ignore_patterns(".protodactyl"))
        shutil.copytree(ROOT / "crates/protodactyl-cli/tests/fixtures/budget/web-login", web / "capture")
        fresh = work / "fresh"
        ops = ROOT / "examples" / "showcase" / "food" / "ops.json"

        def reset():
            shutil.rmtree(fresh, ignore_errors=True)
            fresh.mkdir()
            subprocess.run([binary, "init", "--kit", "ios"], cwd=fresh, capture_output=True, check=True)

        speed = {
            "apply a 3-screen app": timed([binary, "apply", str(ops)], fresh, args.runs, before=reset),
            "validate": timed([binary, "validate"], fresh, args.runs),
            "render one screen, 1x": timed([binary, "render", "home", "--frame", "--scale", "1", "--out", "home.png"], fresh, args.runs),
            "render one screen, 3x": timed([binary, "render", "home", "--frame", "--scale", "3", "--out", "home.png"], fresh, args.runs),
            "context for one screen": timed([binary, "context", "home", "--target", "web"], fresh, args.runs),
            "compare a saved capture": timed([binary, "compare", "login", "--target", "web", "--capture", "capture"], web, args.runs),
            "compare a live page (starts a browser)": timed([binary, "compare", "login", "--target", "web"], web, max(3, args.runs // 2), allowed=(0, 3)),
        }

        ex = ROOT / "examples"
        text = {
            "login screen, mockup file": size(ex / "web/design/screens/login.json"),
            "login screen, web code": size(ex / "web/index.html", ex / "web/styles.css"),
            "login screen, React Native code": size(ex / "expo/app/index.tsx"),
            "login screen, Flutter code": size(ex / "flutter/lib/login.dart"),
            "login screen, Compose code": size(ex / "compose/app/src/main/kotlin/dev/protodactyl/example/LoginScreen.kt"),
            "login screen, context for the web": len(output([binary, "context", "login", "--target", "web"], web)),
            "food app (3 screens), operations an agent writes": size(ops),
            "food app (3 screens), resulting screen files": size(*sorted((fresh / "design/screens").glob("*.json"))),
            "guide, first page": len(output([binary, "guide"], web)),
            "guide, all chapters": len(output([binary, "guide", "--topic", "all"], web)),
            "protodactyl-mockup skill": size(ROOT / "skills/protodactyl-mockup/SKILL.md"),
        }
    finally:
        shutil.rmtree(work, ignore_errors=True)

    print("| Command | Median | Range |\n| --- | ---: | ---: |")
    for name, row in speed.items():
        print(f"| {name} | {row['median_ms']:.0f} ms | {row['min_ms']:.0f} to {row['max_ms']:.0f} ms |")
    print("\n| Text | Characters |\n| --- | ---: |")
    for name, count in text.items():
        print(f"| {name} | {count:,} |")
    if args.out:
        Path(args.out).write_text(json.dumps({"speed": speed, "characters": text}, indent=2) + "\n", encoding="utf-8")


main()
