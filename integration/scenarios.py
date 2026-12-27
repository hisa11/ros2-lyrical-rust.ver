"""公式の rclcpp / rclpy / ros2cli / rosbag2 を、C版かRust版のコア層の上で動かす。

    scenarios.py                       シナリオ名の一覧
    scenarios.py <名前> <a> <b>         a / b は c か rust。サーバ側を a、クライアント側を b で動かす

RMW の選択と隔離（ドメインID、zenohのルータ）は呼び出し側（tools/integration.sh）が行う。
"""
import atexit
import os
import pathlib
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time

OVERLAY = os.environ["OVERLAY"]
HERE = pathlib.Path(__file__).resolve().parent
SCENARIOS = {}


def scenario(function):
    SCENARIOS[function.__name__] = function
    return function


class Failed(Exception):
    pass


def environment(variant):
    # Zenoh 本体は警告を色付きで標準出力に書く。`ros2 param dump` などの結果に混ざらないように止める。
    env = dict(os.environ, PYTHONUNBUFFERED="1", RCUTILS_COLORIZED_OUTPUT="0", RUST_LOG="error")
    if variant == "rust":
        env["LD_LIBRARY_PATH"] = OVERLAY + ":" + env["LD_LIBRARY_PATH"]
    return env


class Process:
    """裏で動かし続けるプロセス。出力をためておき、正規表現が現れるのを待てる。"""

    def __init__(self, variant, *command):
        self.command = " ".join(map(str, command))
        self.variant = variant
        self.output = ""
        self.changed = threading.Condition()
        self.process = subprocess.Popen(
            list(map(str, command)), env=environment(variant), text=True, errors="replace",
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True,
        )
        atexit.register(self.kill)
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        for line in self.process.stdout:
            with self.changed:
                self.output += line
                self.changed.notify_all()
        with self.changed:
            self.changed.notify_all()

    def expect(self, pattern, timeout=20, count=1):
        deadline = time.monotonic() + timeout
        with self.changed:
            while len(re.findall(pattern, self.output)) < count:
                left = deadline - time.monotonic()
                if left <= 0 or (self.process.poll() is not None and not self.reader.is_alive()):
                    raise Failed(f"[{self.variant}] {self.command}: no /{pattern}/ in\n{self.output}")
                self.changed.wait(min(left, 0.5))
        return re.search(pattern, self.output)

    def loaded(self):
        """C版・Rust版のうち意図した方を読み込んでいるか、プロセスのメモリマップで確かめる。"""
        paths = set()
        for pid in self._tree():
            try:
                maps = pathlib.Path(f"/proc/{pid}/maps").read_text()
            except OSError:
                continue
            paths |= {p for p in re.findall(r"(/\S+\.so[\d.]*)", maps)}
        for library in os.listdir(OVERLAY):
            used = {p for p in paths if p.endswith("/" + library)}
            wrong = {p for p in used if p.startswith(OVERLAY) != (self.variant == "rust")}
            if wrong:
                raise Failed(f"[{self.variant}] {self.command}: wrong library {wrong}")
        if not any(p.endswith("/librcl.so") for p in paths):
            raise Failed(f"{self.command}: librcl.so is not loaded")

    def _tree(self):
        pids = [self.process.pid]
        for pid in pids:
            try:
                for task in pathlib.Path(f"/proc/{pid}/task").iterdir():
                    pids += map(int, (task / "children").read_text().split())
            except OSError:
                pass
        return pids

    def stop(self, timeout=15):
        """Ctrl-C で止め、正常に終わることを確かめる。"""
        self.loaded()
        os.killpg(self.process.pid, signal.SIGINT)
        try:
            code = self.process.wait(timeout)
        except subprocess.TimeoutExpired:
            raise Failed(f"[{self.variant}] {self.command}: does not stop\n{self.output}") from None
        self.reader.join(5)
        if code not in (0, 2, 130, 254, -signal.SIGINT):
            raise Failed(f"[{self.variant}] {self.command}: exit {code}\n{self.output}")
        return self.output

    def kill(self):
        if self.process.poll() is None:
            os.killpg(self.process.pid, signal.SIGKILL)


def run(variant, *command, timeout=40, expect=None, code=0):
    command = list(map(str, command))
    result = subprocess.run(
        command, env=environment(variant), text=True, errors="replace", timeout=timeout,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    output = result.stdout + result.stderr
    if result.returncode != code or (expect and not re.search(expect, output)):
        raise Failed(f"[{variant}] {' '.join(command)}: exit {result.returncode}\n{output}")
    return result.stdout


def helper(variant, name, *arguments):
    return Process(variant, "python3", HERE / "nodes.py", name, *arguments)


def eventually(variant, *command, expect, attempts=15):
    """相手の発見を待つ必要がある ros2 コマンドを、期待した出力になるまで繰り返す。"""
    for attempt in range(attempts):
        try:
            return run(variant, *command, expect=expect)
        except Failed:
            if attempt == attempts - 1:
                raise
            time.sleep(0.5)


@scenario
def talker_listener(a, b):
    """rclcpp → rclpy と rclpy → rclcpp"""
    for talker, listener in (("demo_nodes_cpp", "demo_nodes_py"), ("demo_nodes_py", "demo_nodes_cpp")):
        heard = Process(b, "ros2", "run", listener, "listener")
        said = Process(a, "ros2", "run", talker, "talker")
        heard.expect(r"\[listener\]: I heard: \[Hello World: \d+\]", count=3)
        said.expect(r"\[INFO\] \[\d+\.\d+\] \[talker\]: Publishing: [\"']Hello World: \d+[\"']")
        said.stop()
        heard.stop()


@scenario
def service(a, b):
    server = Process(a, "ros2", "run", "demo_nodes_cpp", "add_two_ints_server")
    run(b, "ros2", "run", "demo_nodes_py", "add_two_ints_client", expect=r"Result of add_two_ints: 5")
    run(b, "ros2", "service", "call", "/add_two_ints", "example_interfaces/srv/AddTwoInts",
        "{a: 40, b: 2}", expect=r"sum=42")
    server.stop()
    server = Process(a, "ros2", "run", "demo_nodes_py", "add_two_ints_server")
    run(b, "ros2", "run", "demo_nodes_cpp", "add_two_ints_client", expect=r"Result of add_two_ints: 5")
    server.stop()


@scenario
def service_introspection(a, b):
    server = Process(a, "ros2", "run", "demo_nodes_cpp", "introspection_service")
    client = Process(a, "ros2", "run", "demo_nodes_cpp", "introspection_client")
    for node in ("introspection_service", "introspection_client"):
        parameter = node.split("_")[1] + "_configure_introspection"
        eventually(b, "ros2", "param", "set", f"/{node}", parameter, "contents", expect="successful")
    events = Process(b, "ros2", "service", "echo", "--flow-style", "/add_two_ints")
    for event in ("REQUEST_SENT", "REQUEST_RECEIVED", "RESPONSE_SENT", "RESPONSE_RECEIVED"):
        events.expect(event)
    events.stop()
    client.stop()
    server.stop()


@scenario
def parameters(a, b):
    with tempfile.TemporaryDirectory() as directory:
        file = pathlib.Path(directory, "params.yaml")
        file.write_text(
            "/**:\n  ros__parameters:\n    from_file: [1.5, 2.5]\n"
            "/ns/renamed:\n  ros__parameters:\n    nested: {text: 'こんにちは', flag: true}\n"
        )
        node = Process(
            a, "ros2", "run", "demo_nodes_cpp", "parameter_blackboard", "--ros-args",
            "-r", "__node:=renamed", "-r", "__ns:=/ns", "-p", "answer:=42", "--params-file", file,
        )
        name = "/ns/renamed"
        eventually(b, "ros2", "param", "get", name, "answer", expect="Integer value is: 42")
        # ros2 コマンドは起動のたびに相手を探し直し、混んでいると公式版どうしでも Node not found になる。
        eventually(b, "ros2", "param", "get", name, "nested.text", expect="こんにちは")
        eventually(b, "ros2", "param", "set", name, "added", "[a, b]", expect="successful")
        dumped = run(b, "ros2", "param", "dump", name)
        for expected in ("answer: 42", "flag: true", "- 1.5", "- a"):
            if expected not in dumped:
                raise Failed(f"param dump: no {expected!r} in\n{dumped}")
        file.write_text(dumped)
        run(b, "ros2", "param", "load", name, file, expect="Set parameter answer successful")
        node.stop()


@scenario
def graph(a, b):
    talker = Process(
        a, "ros2", "run", "demo_nodes_cpp", "talker", "--ros-args", "-r", "chatter:=/some/where",
    )
    talker.expect("Publishing")
    eventually(b, "ros2", "node", "list", "--no-daemon", expect=r"(?m)^/talker$")
    eventually(b, "ros2", "topic", "list", "-t", "--no-daemon", expect=r"/some/where \[\w+/msg/String\]")
    eventually(b, "ros2", "node", "info", "/talker", expect=r"/some/where: \w+/msg/String")
    eventually(b, "ros2", "topic", "info", "-v", "/some/where", expect=r"Topic type hash: RIHS01_[0-9a-f]{64}")
    eventually(b, "ros2", "service", "list", "--no-daemon", expect="/talker/get_type_description")
    run(b, "ros2", "topic", "echo", "--once", "/some/where", expect="data: 'Hello World")
    rate = Process(b, "ros2", "topic", "hz", "/some/where")
    rate.expect(r"average rate: 1\.[01]|average rate: 0\.9")
    rate.stop()
    talker.stop()


@scenario
def bag(a, b):
    with tempfile.TemporaryDirectory() as directory:
        path = pathlib.Path(directory, "bag")
        talker = Process(a, "ros2", "run", "demo_nodes_cpp", "talker")
        recorder = Process(b, "ros2", "bag", "record", "-o", path, "--topics", "/chatter")
        recorder.expect("Subscribed to topic '/chatter'")
        talker.expect("Publishing", count=len(re.findall("Publishing", talker.output)) + 4)
        recorder.stop()
        talker.stop()
        run(b, "ros2", "bag", "info", path, expect=r"Topic: /chatter \| Type: \w+/msg/String \| Count: [3-9]")
        listener = Process(a, "ros2", "run", "demo_nodes_cpp", "listener")
        eventually(b, "ros2", "node", "list", "--no-daemon", expect="/listener")
        run(b, "ros2", "bag", "play", path, "--delay", "2", "--disable-keyboard-controls")
        listener.expect(r"I heard: \[Hello World: \d+\]", count=2)
        listener.stop()


@scenario
def action(a, b):
    server = helper(a, "action_server")
    server.expect("ready")
    goal = ("ros2", "action", "send_goal", "--feedback", "/fibonacci", "test_msgs/action/Fibonacci", "{order: 6}")
    output = run(b, *goal, expect="Goal finished with status: SUCCEEDED")
    if "Feedback:" not in output or not re.search(r"- 3\n- 5\n", output):
        raise Failed(output)
    eventually(b, "ros2", "action", "list", "-t", expect=r"/fibonacci \[test_msgs/action/Fibonacci\]")
    helper(b, "action_cancel").expect("canceled: True")
    server.stop()


@scenario
def lifecycle(a, b):
    node = helper(a, "lifecycle_node")
    node.expect("ready")
    eventually(b, "ros2", "lifecycle", "nodes", expect="/managed")
    eventually(b, "ros2", "lifecycle", "get", "/managed", expect=r"unconfigured \[1\]")
    for transition, state in (("configure", "inactive"), ("activate", "active"), ("deactivate", "inactive"),
                              ("cleanup", "unconfigured")):
        run(b, "ros2", "lifecycle", "set", "/managed", transition, expect="Transitioning successful")
        run(b, "ros2", "lifecycle", "get", "/managed", expect=rf"(?m)^{state} ")
    node.stop()


@scenario
def sim_time(a, b):
    """/clock で進む時刻のタイマー。実時間の10倍で進める。"""
    clock = helper(a, "fast_clock")
    timer = helper(b, "sim_timer", "--ros-args", "-p", "use_sim_time:=true")
    timer.expect(r"tick 20 ")
    rate = float(timer.expect(r"tick 20 wall=(\d+\.\d+)").group(1))
    if not 1.0 < rate < 4.0:  # 1秒周期 x 20回 = シミュレーション時間20秒 = 実時間およそ2秒
        raise Failed(f"20 ticks took {rate} s\n{timer.output}")
    timer.stop()
    clock.stop()


@scenario
def components(a, b):
    container = Process(a, "ros2", "run", "rclcpp_components", "component_container_mt")
    for node in ("Talker", "Listener"):
        eventually(b, "ros2", "component", "load", "/ComponentManager", "demo_nodes_cpp",
                   f"demo_nodes_cpp::{node}", expect="Loaded component")
    container.expect(r"I heard: \[Hello World: \d+\]", count=3)
    run(b, "ros2", "component", "list", expect="/listener")
    container.stop()


@scenario
def launch(a, b):
    """launch と、--log-level / ログファイル / rosout"""
    with tempfile.TemporaryDirectory() as directory:
        os.environ["ROS_LOG_DIR"] = directory
        launched = Process(a, "ros2", "launch", "demo_nodes_cpp", "talker_listener_launch.py")
        launched.expect(r"\[listener\]: I heard:", count=2)
        run(b, "ros2", "topic", "echo", "--once", "--filter", "'talker' in m.name", "/rosout",
            expect="Publishing: ''Hello World")
        launched.stop()
        logs = [p.read_text() for p in pathlib.Path(directory).rglob("talker*.log")]
        if not any("Publishing: 'Hello World" in log for log in logs):
            raise Failed(f"no log file: {list(pathlib.Path(directory).rglob('*'))}")


def main():
    if len(sys.argv) == 1:
        print("\n".join(SCENARIOS))
        return 0
    name, a, b = sys.argv[1:]
    try:
        SCENARIOS[name](a, b)
    except (Failed, subprocess.TimeoutExpired) as error:
        print(error)
        return 1
    finally:
        subprocess.run(["ros2", "daemon", "stop"], env=environment(b), stdout=subprocess.DEVNULL)
    return 0


if __name__ == "__main__":
    status = main()
    sys.stdout.flush()
    sys.exit(status)
