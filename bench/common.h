// ベンチ共通部。1項目を既定で0.2秒以上回し、1回あたりのナノ秒を "名前 ns" で出す。
#pragma once
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static inline double now_ns(void)
{
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e9 + t.tv_nsec;
}

#define BENCH(name, body) \
  do { \
    const char * only = getenv("BENCH_ONLY"); \
    if (only && !strstr(name, only)) {break;} \
    unsigned long n = 1; \
    for (;; ) { \
      double t0 = now_ns(); \
      for (unsigned long i = 0; i < n; i++) {body;} \
      double dt = now_ns() - t0; \
      if (dt > 1e8) {printf("%s %.1f\n", name, dt / n); fflush(stdout); break;} \
      n = dt < 1e6 ? n * 10 : (unsigned long)(n * 1.3e8 / dt) + 1; \
    } \
  } while (0)

// 通信を閉じずに main から戻ると、動いている RMW のスレッドと終了処理がぶつかってまれに落ちる。
#define BENCH_EXIT() do {fflush(stdout); _exit(0);} while (0)
