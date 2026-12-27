#!/usr/bin/env python3
"""マイコン（FreeRTOS + micro-ROS）と ROS 2 をシリアルでつなぎ、途中で起きる故障から戻れるかを見る。

    マイコン(mcu.elf) ─ pty ─ このスクリプト（雑音・断線）─ pty ─ micro_ros_agent ─ DDS ─ ROS 2 ノード

使い方: tools/dev.sh exec stability/rtos/run.sh
Agent と ROS 2 ノードが、試す側（C版かRust版）のコア層を使う。マイコン側はいつも同じ。
"""
import collections
import os
import random
import select
import signal
import subprocess
import sys
import threading
import time
import tty

import rclpy
from geometry_msgs.msg import Quaternion
from rclpy.qos import qos_profile_sensor_data
from std_msgs.msg import Int32

ROOT = "/ws/target/rtos"
AGENT = f"{ROOT}/agent/install/lib/micro_ros_agent/micro_ros_agent"
OUT = os.environ.get("OUT", "/ws/target/stability/out")


class Wire:
    """2本の pty の間でバイト列を渡す。"""

    def __init__(self):
        self.noise = 0.0  # 1バイトが化ける確率
        self.cut = False
        self.bytes = 0
        pairs = [os.openpty(), os.openpty()]
        for master, slave in pairs:
            tty.setraw(slave)
        self.masters = [pair[0] for pair in pairs]
        self.paths = [os.ttyname(pair[1]) for pair in pairs]
        self.slaves = [pair[1] for pair in pairs]  # 開いたままにして、相手が閉じても EIO にしない
        for master in self.masters:
            os.set_blocking(master, False)
        threading.Thread(target=self._relay, daemon=True).start()

    def _relay(self):
        while True:
            for source in select.select(self.masters, [], [])[0]:
                data = bytearray(os.read(source, 4096))
                if self.cut:
                    continue
                if self.noise:
                    for i in range(len(data)):
                        if random.random() < self.noise:
                            data[i] ^= 1 << random.randrange(8)
                self.bytes += len(data)
                try:
                    os.write(self.masters[self.masters[0] == source], data)
                except BlockingIOError:
                    pass  # 読む相手がいない。実物の UART と同じく捨てる


class Bench:
    def __init__(self, variant):
        self.log = open(f"{OUT}/rtos-{variant}.log", "w")
        self.wire = Wire()
        self.sent = {}
        self.command = 0
        self.latest = None
        self.arrivals = []
        self.round_trips = collections.deque(maxlen=100000)
        self.dead = []
        rclpy.init()
        self.node = rclpy.create_node("robot")
        self.publisher = self.node.create_publisher(Int32, "mcu/cmd", qos_profile_sensor_data)
        self.node.create_subscription(Quaternion, "mcu/status", self._status, qos_profile_sensor_data)
        self.node.create_timer(0.02, self._send)
        self.start_agent()
        self.start_mcu()
        self.spinner = threading.Thread(target=self._spin, daemon=True)
        self.spinner.start()

    def _spin(self):
        try:
            rclpy.spin(self.node)
        except Exception as error:  # noqa: BLE001 終了時の例外も記録する
            print("spin:", error, file=self.log, flush=True)

    def start_agent(self):
        environment = dict(os.environ, LD_LIBRARY_PATH=f"{os.environ['LD_LIBRARY_PATH']}:{ROOT}/agent/install/lib")
        self.agent = subprocess.Popen(
            [AGENT, "serial", "--dev", self.wire.paths[1], "-b", "921600", "-v3"],
            env=environment, stdout=self.log, stderr=self.log)

    def start_mcu(self):
        self.mcu = subprocess.Popen([f"{ROOT}/mcu.elf", self.wire.paths[0]], stdout=self.log, stderr=self.log)

    def _send(self):
        self.command += 1
        self.sent[self.command] = time.monotonic()
        self.publisher.publish(Int32(data=self.command))

    def _status(self, message):
        now = time.monotonic()
        self.arrivals.append(now)
        self.latest = message
        sent = self.sent.pop(int(message.y), None)
        if sent:
            self.round_trips.append(now - sent)

    def wait_recovery(self, limit=30.0):
        """今より後に出した指令がマイコンに届き、その返事が戻るまでの秒数。"""
        start, first = time.monotonic(), self.command + 1
        while time.monotonic() - start < limit:
            if self.latest and self.latest.y >= first:
                return time.monotonic() - start
            for name in ("agent", "mcu"):
                process = getattr(self, name)
                if process.poll() is not None and (name, process.pid) not in self.dead:
                    self.dead.append((name, process.pid))
                    print(f"    {name} が終了した: {process.returncode}")
            time.sleep(0.005)
        return None

    def rate(self, seconds):
        time.sleep(seconds)
        since = time.monotonic() - seconds
        return sum(t >= since for t in list(self.arrivals)) / seconds


def report(what, recovery, note=""):
    ok = recovery is not None
    print(f"  {what:<44} {f'{recovery:.1f}秒で復帰' if ok else '戻らない'}  {note}", flush=True)
    return ok


def main():
    variant = sys.argv[1]
    bench = Bench(variant)
    ok = report("起動して最初の往復", bench.wait_recovery())
    bench.round_trips.clear()
    rate = bench.rate(5)
    trips = sorted(bench.round_trips)
    if trips:
        print(f"  平常時 {rate:.0f} 回/秒  往復 中央 {trips[len(trips) // 2] * 1e3:.1f} ms  最大 {trips[-1] * 1e3:.1f} ms")

    bench.agent.kill()
    bench.agent.wait()
    time.sleep(3)
    bench.start_agent()
    ok &= report("Agent が突然死、3秒後に起動し直す", bench.wait_recovery())

    os.kill(bench.agent.pid, signal.SIGSTOP)
    time.sleep(3)
    os.kill(bench.agent.pid, signal.SIGCONT)
    ok &= report("Agent が3秒固まる（PCの性能低下）", bench.wait_recovery())

    bench.mcu.kill()
    bench.mcu.wait()
    bench.start_mcu()
    ok &= report("マイコンのリセット（Agent はそのまま）", bench.wait_recovery())

    bench.wire.cut = True
    time.sleep(3)
    bench.wire.cut = False
    ok &= report("ケーブルが3秒抜ける", bench.wait_recovery())

    bench.wire.noise = 0.001
    noisy = bench.rate(5)
    bench.wire.noise = 0
    ok &= report("5秒間、1000バイトに1回化ける", bench.wait_recovery(), f"その間 {noisy:.0f} 回/秒")

    heap = bench.latest.w
    slowest = 0.0
    for _ in range(5):
        bench.agent.kill()
        bench.agent.wait()
        time.sleep(0.5)
        bench.start_agent()
        recovery = bench.wait_recovery()
        if recovery is None:
            slowest = None
            break
        slowest = max(slowest, recovery)
    ok &= report("Agent の起動し直しを5回", slowest, f"マイコンの空きヒープの変化 {bench.latest.w - heap:+.0f} byte")

    print(f"  マイコンの制御周期の最大の遅れ {bench.latest.z:.0f} ms（1ms 周期、最後にリセットしてから）")
    print(f"  最後の状態: Agent {bench.agent.poll()} マイコン {bench.mcu.poll()}（None = 動作中）", flush=True)
    ok &= bench.agent.poll() is None and bench.mcu.poll() is None
    bench.mcu.kill()
    bench.agent.send_signal(signal.SIGINT)
    try:
        print(f"  Agent を SIGINT で終了: {bench.agent.wait(10)}")
    except subprocess.TimeoutExpired:
        bench.agent.kill()
        print("  Agent が SIGINT で終わらない")
        ok = False
    rclpy.shutdown()
    bench.spinner.join(5)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
