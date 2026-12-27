"""操作 × 失敗させる確保の番号 を総当たりし、C版とRust版の終わり方を並べる。

    tools/dev.sh exec python3 stability/nomem.py [core|any|first] [操作...]
core: 置き換えた9ライブラリが直接行う確保だけ。any: rclcpp・RMW・libstdc++ も含む全部。
first: core と同じ確保を、プロセスで最初の1回の操作で失敗させる（毎回起動し直す）。
落ちたときは、最も内側のライブラリ（libc と libstdc++ は除く）を数えて最後に並べる。
"""
import collections
import concurrent.futures
import os
import re
import signal
import subprocess
import sys

BIN = "/ws/target/stability"
OVERLAY = os.environ.get("OVERLAY", "/ws/target/overlay/lib")
scope = sys.argv[1] if len(sys.argv) > 1 else "core"
os.makedirs(f"{BIN}/out", exist_ok=True)


def crashed_in(trace):
    """abort_trace.so が書いた呼び出し履歴から、最も内側のライブラリ。"""
    names = re.findall(r"([\w.+-]+?\.so)[\w.]*\(", trace.rpartition("== trace")[2])
    return next((n for n in names if not re.match(r"abort_trace|allocfail|lib(c|stdc\+\+|gcc_s)\.so", n)), "本体")


def run(variant, operation, domain):
    env = dict(os.environ, LD_PRELOAD=f"{BIN}/allocfail.so:{BIN}/abort_trace.so", ROS_DOMAIN_ID=str(domain), ROS_LOG_DIR=f"{BIN}/out/nomem-log")
    if variant == "rust":
        env["LD_LIBRARY_PATH"] = OVERLAY + ":" + env["LD_LIBRARY_PATH"]
    counts, crashes, n = collections.Counter(), [], 1
    for _ in range(4000 if scope == "first" else 400):
        with open(f"{BIN}/out/nomem-{variant}-{scope}-{operation}.err", "a+", errors="replace") as errors:
            before = errors.seek(0, os.SEEK_END)
            try:
                process = subprocess.run([f"{BIN}/nomem", scope, operation, str(n)], env=env, text=True, errors="replace",
                                         stdout=subprocess.PIPE, stderr=errors, timeout=120)
                code, output = process.returncode, process.stdout
            except subprocess.TimeoutExpired as stuck:
                code, output = "hang", (stuck.stdout or b"").decode(errors="replace")
            errors.seek(before)
            trace = errors.read()
        lines = [line for line in output.splitlines() if line.startswith(("begin ", "absorbed", "bad_alloc", "exception", "done"))]
        counts.update(line for line in lines if not line.startswith(("begin", "done")))
        begun = [int(line.split()[1]) for line in lines if line.startswith("begin")]
        if lines and lines[-1] == "done":
            return variant, operation, counts, crashes, begun[-1] - 1
        if not begun:
            crashes.append((n, f"no output, exit {code}"))
            return variant, operation, counts, crashes, n
        if scope == "first" and code == 0:
            n = begun[-1] + 1
            continue
        how = code if isinstance(code, str) else signal.Signals(-code).name if code < 0 else f"exit {code}"
        crashes.append((begun[-1], how))
        if how.startswith("SIG"):
            places[variant][crashed_in(trace)] += 1
        counts[how] += 1
        n = begun[-1] + 1
    return variant, operation, counts, crashes, n


operations = sys.argv[2:] or subprocess.run(
    [f"{BIN}/nomem", "core", "list", "1"], env=dict(os.environ, LD_PRELOAD=f"{BIN}/allocfail.so"), text=True, capture_output=True
).stdout.split()
places = {"c": collections.Counter(), "rust": collections.Counter()}
jobs = [(variant, operation) for operation in operations for variant in ("c", "rust")]
with concurrent.futures.ThreadPoolExecutor(int(os.environ.get("JOBS", "3"))) as pool:
    results = list(pool.map(lambda job: run(*job[1], 1 + job[0]), enumerate(jobs)))
# 落ちたプロセスが残した共有メモリを片付ける。何千回も落とすので、放っておくと /dev/shm が満杯になり、ほかの試験が失敗する
subprocess.run(["fastdds", "shm", "clean"], capture_output=True)
total = {"c": collections.Counter(), "rust": collections.Counter()}
for variant, operation, counts, crashes, tried in results:
    total[variant].update(counts)
    print(f"{operation:16}{variant:5} 確保 {tried:4}  " + "  ".join(f"{k}={v}" for k, v in sorted(counts.items()))
          + ("   落ちた番号 " + " ".join(str(n) for n, _ in crashes[:12]) if crashes else ""))
for variant, counts in total.items():
    print("合計", variant, dict(sorted(counts.items())))
    if places[variant]:
        print("  落ちた場所", dict(places[variant].most_common()))
