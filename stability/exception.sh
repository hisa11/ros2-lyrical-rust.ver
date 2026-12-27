#!/bin/bash
# stability/exception.cpp を C版とRust版で動かす。 使い方: tools/dev.sh exec stability/exception.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
set +u
"$here/build.sh" exception
export ROS_LOG_DIR=/tmp/exception_log RCUTILS_LOGGING_USE_STDOUT=0
status=0
for version in c rust; do
  echo "== $version"
  for part in "" sublogger publisher; do
    variant $version "$BIN/exception" $part 2>/tmp/exception-$version.err || {
      echo "終了コード $?"
      # sublogger と publisher は、C版では解放済みのものが表に残って落ちる
      [ "$version" = c ] && [ -n "$part" ] || { status=1; tail -2 /tmp/exception-$version.err; }
    }
  done
done
exit $status
