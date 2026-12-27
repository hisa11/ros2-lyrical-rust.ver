// 実時間スレッドが使う「ログが有効か」の判定が、優先度の低いスレッドに待たされないか。
//   rt_log <秒>
// 1つのCPUに3本を固定する。高（FIFO 80）: 1ms ごとに判定。中（FIFO 50）: 20ms ごとに 8ms 計算で占有。
// 低（通常）: レベルを変え続ける。低がロックを持ったまま中に押しのけられると、高が 8ms 待つ（優先度逆転）。
// libs: -lrcutils -lpthread
#define _GNU_SOURCE
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <rcutils/logging.h>

static atomic_int running = 1;
static long worst_ns, over_1ms, calls;
static atomic_long changes;

static long now_ns(void)
{
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000000000L + t.tv_nsec;
}

static void sleep_until(long at)
{
  struct timespec t = {at / 1000000000L, at % 1000000000L};
  while (clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &t, NULL)) {}
}

static void * high(void * unused)
{
  long next = now_ns();
  while (running) {
    sleep_until(next += 1000000);
    long start = now_ns();
    rcutils_logging_logger_is_enabled_for("robot.control", RCUTILS_LOG_SEVERITY_DEBUG);
    long took = now_ns() - start;
    if (took > worst_ns) {worst_ns = took;}
    over_1ms += took > 1000000;
    calls++;
  }
  return unused;
}

static void * middle(void * unused)
{
  long next = now_ns();
  while (running) {
    sleep_until(next += 20000000);
    for (long start = now_ns(); now_ns() - start < 8000000; ) {}
  }
  return unused;
}

static void * low(void * unused)
{
  char name[32];
  for (unsigned i = 0; running; i++) {
    snprintf(name, sizeof(name), "robot.part%u", i % 50);
    if (rcutils_logging_set_logger_level(name, i % 2 ? RCUTILS_LOG_SEVERITY_DEBUG : RCUTILS_LOG_SEVERITY_WARN) != 0) {
      abort();
    }
    changes++;
  }
  return unused;
}

static pthread_t start(void * (*body)(void *), int priority)
{
  pthread_t thread;
  pthread_attr_t attributes;
  pthread_attr_init(&attributes);
  cpu_set_t cpus;
  CPU_ZERO(&cpus);
  CPU_SET(3, &cpus);
  pthread_attr_setaffinity_np(&attributes, sizeof(cpus), &cpus);
  if (priority) {
    struct sched_param parameter = {.sched_priority = priority};
    pthread_attr_setinheritsched(&attributes, PTHREAD_EXPLICIT_SCHED);
    pthread_attr_setschedpolicy(&attributes, SCHED_FIFO);
    pthread_attr_setschedparam(&attributes, &parameter);
  }
  int error = pthread_create(&thread, &attributes, body, NULL);
  if (error) {fprintf(stderr, "pthread_create: %s\n", strerror(error)); exit(2);}
  return thread;
}

int main(int argc, char ** argv)
{
  if (rcutils_logging_initialize() != RCUTILS_RET_OK) {return 1;}
  if (rcutils_logging_set_logger_level("robot.other", RCUTILS_LOG_SEVERITY_DEBUG)) {return 1;}
  pthread_t threads[3] = {start(high, 80), start(middle, 50), start(low, 0)};
  sleep_until(now_ns() + (argc > 1 ? atol(argv[1]) : 10) * 1000000000L);
  running = 0;
  for (int i = 0; i < 3; i++) {pthread_join(threads[i], NULL);}
  printf("calls %ld  worst %.1f us  over_1ms %ld  level_changes %ld\n", calls, worst_ns / 1e3, over_1ms, changes);
  return 0;
}
