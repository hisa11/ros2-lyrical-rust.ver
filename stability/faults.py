"""動いている模擬ロボット（soak.cpp の robot と peer）に外乱を与え、去ったあとに元へ戻るかを C版とRust版で比べる。

    tools/faults.sh [外乱...]        省略時は全部。RMW="rmw_fastrtps_cpp" で絞れる

判定は、外乱が去ってから、指令の往復・サービス・アクションの3つが全て元の8割以上の速さに戻るまでの秒数。
"""
import concurrent.futures
import fcntl
import os
import pathlib
import re
import signal
import subprocess
import sys
import time

BIN, OUT = "/ws/target/stability", pathlib.Path(os.environ.get("OUT", "/ws/target/stability/out/faults"))
OVERLAY = os.environ.get("OVERLAY", "/ws/target/overlay/lib")
ISOLATED = "/opt/ros/lyrical/lib/rmw_test_fixture_implementation/run_rmw_isolated"
RMWS = os.environ.get("RMW", "rmw_fastrtps_cpp rmw_cyclonedds_cpp rmw_zenoh_cpp").split()
FAULTS = {}


def fault(function):
    FAULTS[function.__name__] = function
    return function


class Bench:
    def __init__(self, name, variant, rmw, number, **extra):
        self.log = OUT / f"{name}-{variant}-{rmw}"
        self.env = dict(os.environ, RMW_IMPLEMENTATION=rmw, ROS_LOG_DIR=f"{self.log}-ros", REPORT="0.5", RATE="100",
                        CHURN="0", ROS_DOMAIN_ID=str(1 + number % 90), **extra)
        if variant == "rust":
            self.env.update(LD_LIBRARY_PATH=OVERLAY + ":" + os.environ["LD_LIBRARY_PATH"], LD_BIND_NOW="1")
        self.started = time.monotonic()
        self.peer, self.robot = None, None

    def spawn(self, role, **options):
        options.setdefault("stdout", open(f"{self.log}-{role}.txt", "ab"))
        options.setdefault("stderr", open(f"{self.log}-{role}.err", "ab"))
        process = subprocess.Popen([f"{BIN}/soak", role, "600"], env=self.env, **options)
        setattr(self, role, process)
        return process

    def samples(self):
        found = []
        for line in pathlib.Path(f"{self.log}-robot.txt").read_text(errors="replace").splitlines():
            values = dict(re.findall(r"(\w+)=([\d./]+)", line)) if line.startswith("robot t=") else {}
            if "errors" in values:
                found.append((float(values["t"]), int(values["echoed"]), int(values["service"].split("/")[0]),
                              int(values["action"].split("/")[0]), float(values["late_us"]), int(values["errors"]), values))
        return found

    def rates(self, seconds=2):
        rows = self.samples()[-int(seconds * 2) - 1:]
        if len(rows) < 2:
            return (0, 0, 0)
        return tuple((rows[-1][i] - rows[0][i]) / (seconds * 1.0) for i in (1, 2, 3))

    def healthy(self, seconds=1):
        now = self.rates(seconds)
        return all(rate >= 0.8 * wanted for rate, wanted in zip(now, (100, 50, 10)))

    def wait_healthy(self, timeout):
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if self.robot.poll() is not None:
                return f"robot が終了({self.robot.returncode})"
            if self.healthy():
                return round(time.monotonic() - start, 1)
            time.sleep(0.25)
        return "戻らない " + "/".join(f"{rate:.0f}" for rate in self.rates())

    def stop(self):
        codes = []
        for process in (self.robot, self.peer):
            if process is None:
                continue
            if process.poll() is None:
                process.send_signal(signal.SIGCONT)
                process.send_signal(signal.SIGINT)
            try:
                codes.append(process.wait(10))
            except subprocess.TimeoutExpired:
                process.kill()
                codes.append("停止しない")
        return "" if codes == [0, 0] else f"  終了コード {codes}"


def pause(bench, seconds):
    bench.peer.send_signal(signal.SIGSTOP)
    time.sleep(seconds)
    bench.peer.send_signal(signal.SIGCONT)


@fault
def pause_3s(bench):
    """相手が3秒止まる（ページング、熱、デバッガ）"""
    pause(bench, 3)


@fault
def pause_30s(bench):
    """相手が30秒止まる（生存確認の期限を超える）"""
    pause(bench, 30)


@fault
def self_pause_5s(bench):
    """制御側が5秒止まる。戻ったときにタイマーが溜まった分を連発しないか"""
    before = bench.samples()[-1]
    bench.robot.send_signal(signal.SIGSTOP)
    time.sleep(5)
    bench.robot.send_signal(signal.SIGCONT)
    time.sleep(1.5)
    after = bench.samples()[-1]
    sent = int(after[6]["sent"]) - int(before[6]["sent"])
    return f"再開後の送信 {sent / (after[0] - before[0] - 5):.0f}回/s"


@fault
def slow_cpu(bench):
    """両方が8秒間、CPU時間の約15%しか使えない（熱による減速、他の処理に押される）"""
    end = time.monotonic() + 8
    while time.monotonic() < end:
        for process in (bench.robot, bench.peer):
            process.send_signal(signal.SIGSTOP)
        time.sleep(0.085)
        for process in (bench.robot, bench.peer):
            process.send_signal(signal.SIGCONT)
        time.sleep(0.015)


@fault
def kill_peer(bench):
    """相手が突然死して、2秒後に起動し直す（OOM killer、電源断）。5回くり返す"""
    for round in range(5):
        bench.peer.kill()
        bench.peer.wait()
        time.sleep(2 if round == 4 else 0.5)
        bench.spawn("peer")
        time.sleep(1.5)


@fault
def shm_full(bench):
    """/dev/shm が5秒間いっぱいになる"""
    filler = pathlib.Path(f"/dev/shm/filler-{bench.log.name}")
    try:  # 同時に走る他の組が先に埋めていれば、作る時点で失敗する。どちらでも満杯
        with open(filler, "wb", buffering=0) as file:
            while True:
                file.write(bytes(1 << 20))
    except OSError:
        pass
    time.sleep(5)
    filler.unlink(missing_ok=True)


@fault
def fd_exhausted(bench):
    """fd の上限まで5秒間、ファイルもソケットも開けない。その間もノードを作り続ける"""
    used = len(os.listdir(f"/proc/{bench.robot.pid}/fd"))
    subprocess.run(["prlimit", f"--pid={bench.robot.pid}", f"--nofile={used}:4096"], check=True)
    time.sleep(5)
    subprocess.run(["prlimit", f"--pid={bench.robot.pid}", "--nofile=1024:4096"], check=True)


@fault
def memory_exhausted(bench):
    """仮想メモリの上限を今の大きさにして5秒間、新しいメモリを取れなくする。その間もノードを作り続ける"""
    size = int(re.search(r"VmSize:\s+(\d+)", pathlib.Path(f"/proc/{bench.robot.pid}/status").read_text())[1]) * 1024
    subprocess.run(["prlimit", f"--pid={bench.robot.pid}", f"--as={size}:unlimited"], check=True)
    time.sleep(5)
    subprocess.run(["prlimit", f"--pid={bench.robot.pid}", "--as=unlimited:unlimited"], check=True)


@fault
def log_disk_full(bench):
    """ログの保存先がいっぱいになる（/small は 256KB の tmpfs）"""
    time.sleep(12)
    left = os.statvfs("/small")
    return f"残り {left.f_bavail * left.f_bsize // 1024}KB"


@fault
def output_stuck(bench):
    """標準エラー出力の読み手が6秒間読まない（launch や ssh の詰まり）"""
    before = bench.samples()[-1]
    bench.reading.clear()
    time.sleep(6)
    during = bench.samples()[-1]
    bench.reading.set()
    return f"詰まっている間の制御ループ {(int(during[6]['sent']) - int(before[6]['sent'])) / 6:.0f}回/s"


def run(name, variant, rmw, number):
    import threading
    extra = {}
    if name in ("fd_exhausted", "memory_exhausted"):
        extra["CHURN"] = "5"
    if name == "output_stuck":
        extra["RCUTILS_LOGGING_BUFFERED_STREAM"] = "0"
    bench = Bench(name, variant, rmw, number)
    bench.env.update(extra)
    if name == "log_disk_full":
        bench.env["ROS_LOG_DIR"] = f"/small/{variant}-{rmw}"
    try:
        bench.spawn("peer")
        if name == "output_stuck":
            bench.reading = threading.Event()
            bench.reading.set()
            robot = bench.spawn("robot", stderr=subprocess.PIPE)
            fcntl.fcntl(robot.stderr.fileno(), fcntl.F_SETPIPE_SZ, 4096)  # 早く詰まるように、パイプを小さくする

            def drain():
                while True:
                    bench.reading.wait()
                    if not os.read(robot.stderr.fileno(), 65536):
                        return
            threading.Thread(target=drain, daemon=True).start()
        else:
            bench.spawn("robot")
        ready = bench.wait_healthy(30)
        if isinstance(ready, str):
            return f"始められない: {ready}" + bench.stop()
        time.sleep(1.5)
        note = FAULTS[name](bench)
        recovered = bench.wait_healthy(45)
        time.sleep(1)
        last = bench.samples()[-1]
        text = f"{recovered} 秒で復帰" if not isinstance(recovered, str) else recovered
        if last[5]:
            text += f"  例外 {last[5]}回"
        if note:
            text += "  " + note
        return text + bench.stop()
    finally:
        for process in (bench.robot, bench.peer):
            if process and process.poll() is None:
                process.kill()


def main():
    if sys.argv[1:2] == ["--one"]:
        name, variant, rmw, number = sys.argv[2:]
        print(run(name, variant, rmw, int(number)))
        return
    subprocess.run(["rm", "-rf", OUT], check=True)
    OUT.mkdir(parents=True)
    names = sys.argv[1:] or list(FAULTS)
    jobs, number = [], 0
    for name in names:
        for rmw in RMWS:
            for variant in ("c", "rust"):
                number += 1
                jobs.append((name, variant, rmw, str(number)))

    def one(job):
        # zenoh のルータや DDS のドメインを、他の組と混ざらないように分ける
        env = dict(os.environ, RMW_IMPLEMENTATION=job[2], ROS_DOMAIN_ID=str(1 + int(job[3]) % 90))
        done = subprocess.run([ISOLATED, sys.executable, __file__, "--one", *job], env=env, text=True, capture_output=True)
        lines = done.stdout.strip().splitlines()
        return lines[-1] if lines else "試験の失敗: " + done.stderr[-300:]

    whole_machine = {"shm_full"}  # 他の組を巻き込む外乱は1組ずつ
    parallel = int(os.environ.get("JOBS", "8"))
    shared = [job for job in jobs if job[0] not in whole_machine]
    alone = [job for job in jobs if job[0] in whole_machine]
    results = {}
    with concurrent.futures.ThreadPoolExecutor(parallel) as pool:
        results.update(zip(shared, pool.map(one, shared)))
    results.update((job, one(job)) for job in alone)
    for name in names:
        print(f"\n{name}: {FAULTS[name].__doc__}")
        for job in jobs:
            if job[0] == name:
                print(f"  {job[2]:20}{job[1]:6}{results[job]}")


main()
