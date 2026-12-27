"""置き換えるライブラリの、いま入っている版を `rcutils=7.1.5 rcl=10.4.6 ...` の形で出す。

ビルドのときに librcl.so へ埋め込み、起動時の照合（crates/rcl/src/installed.rs）に使う。
"""
import os
import pathlib
import re
import sys

PACKAGES = [
    "rcutils", "rosidl_runtime_c", "rmw", "rmw_implementation", "rcl_yaml_param_parser",
    "rcl_logging_interface", "rcl", "rcl_action", "rcl_lifecycle",
]
ROOT = pathlib.Path(__file__).resolve().parent.parent
REPOSITORY = {"rosidl_runtime_c": "rosidl", "rcl_yaml_param_parser": "rcl", "rcl_action": "rcl",
              "rcl_lifecycle": "rcl", "rcl_logging_interface": "rcl_logging"}


def installed(package):
    for prefix in os.environ.get("AMENT_PREFIX_PATH", "").split(":"):
        manifest = pathlib.Path(prefix, "share", package, "package.xml")
        if prefix and manifest.is_file():
            return re.search(r"<version[^>]*>\s*([^<\s]+)", manifest.read_text())[1]
    sys.exit(f"{package} not found in AMENT_PREFIX_PATH. Source /opt/ros/lyrical/setup.bash first.")


versions = {package: installed(package) for package in PACKAGES}
tested = dict(
    re.findall(r"^ros2/(\S+) (\S+)", (ROOT / "tools/upstream.lock").read_text(), re.M)
)
for package, version in versions.items():
    if version != tested[REPOSITORY.get(package, package)]:
        print(f"warning: {package} {version} is installed, but the test suites ran against "
              f"{tested[REPOSITORY.get(package, package)]}", file=sys.stderr)
print(" ".join(f"{package}={version}" for package, version in versions.items()))
