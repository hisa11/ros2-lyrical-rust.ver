// ログのレベル・書式・出力先を、読む側と書く側から同時に触り続ける。漏れと競合が無いことを確かめる。
//   race <秒>      tools/dev.sh exec stability/race.sh が、そのまま・TSan・ASan で動かす
// 読む側はロックを取らないので（crates/rcutils/src/logging.rs の Reading）、表の引っ越しと終了処理が要点。
// C版は、これらを同時に呼ぶと守られない（上流の仕様）。Rust版だけの試験。
// libs: -lrcutils -lpthread
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "rcutils/allocator.h"
#include "rcutils/error_handling.h"
#include "rcutils/logging.h"

static atomic_bool stop;
static atomic_long blocks, checks, logs, stored, restarts;

static void * count_allocate(size_t size, void * state)
{
  (void)state;
  void * pointer = malloc(size);
  if (pointer) {atomic_fetch_add(&blocks, 1);}
  return pointer;
}
static void count_free(void * pointer, void * state)
{
  (void)state;
  if (pointer) {atomic_fetch_sub(&blocks, 1);}
  free(pointer);
}
static void * count_reallocate(void * pointer, size_t size, void * state)
{
  (void)state;
  void * larger = realloc(pointer, size);
  if (!pointer && larger) {atomic_fetch_add(&blocks, 1);}
  return larger;
}
static void * count_zero_allocate(size_t count, size_t size, void * state)
{
  (void)state;
  void * pointer = calloc(count, size);
  if (pointer) {atomic_fetch_add(&blocks, 1);}
  return pointer;
}
static rcutils_allocator_t allocator = {
  count_allocate, count_free, count_reallocate, count_zero_allocate, NULL};

static void name_of(char * name, size_t size, unsigned * seed)
{
  snprintf(name, size, "robot.arm%d.joint%d", rand_r(seed) % 40, rand_r(seed) % 40);
}

static void * reader(void * argument)
{
  unsigned seed = (unsigned)(size_t)argument;
  char name[64];
  while (!stop) {
    name_of(name, sizeof(name), &seed);
    bool enabled = rcutils_logging_logger_is_enabled_for(name, RCUTILS_LOG_SEVERITY_INFO);
    (void)enabled;
    int level = rcutils_logging_get_logger_level(name);
    if (level != 0 && level != 10 && level != 20 && level != 30) {
      printf("壊れた値を読んだ: %d\n", level);
      _exit(1);
    }
    atomic_fetch_add_explicit(&checks, 1, memory_order_relaxed);
  }
  return NULL;
}

static void * logger(void * argument)
{
  unsigned seed = (unsigned)(size_t)argument;
  char name[64];
  while (!stop) {
    name_of(name, sizeof(name), &seed);
    rcutils_log(NULL, RCUTILS_LOG_SEVERITY_ERROR, name, "message %d", 1);
    atomic_fetch_add_explicit(&logs, 1, memory_order_relaxed);
  }
  return NULL;
}

static void * writer(void * argument)
{
  unsigned seed = (unsigned)(size_t)argument;
  char name[64];
  while (!stop) {
    name_of(name, sizeof(name), &seed);
    if (rcutils_logging_set_logger_level(name, 10 * (1 + rand_r(&seed) % 3)) != RCUTILS_RET_OK) {rcutils_reset_error();}
    if (rand_r(&seed) % 8 == 0) {rcutils_logging_set_default_logger_level(10 * (1 + rand_r(&seed) % 3));}
    atomic_fetch_add_explicit(&stored, 1, memory_order_relaxed);
  }
  return NULL;
}

static void * restarter(void * argument)
{
  (void)argument;
  while (!stop) {
    usleep(3000);
    if (rcutils_logging_shutdown() != RCUTILS_RET_OK) {rcutils_reset_error();}
    if (rcutils_logging_initialize_with_allocator(allocator) != RCUTILS_RET_OK) {rcutils_reset_error();}
    atomic_fetch_add_explicit(&restarts, 1, memory_order_relaxed);
  }
  return NULL;
}

static int phase(const char * what, int seconds, bool restart)
{
  void * (* roles[])(void *) = {reader, reader, reader, logger, writer, writer, restarter};
  pthread_t threads[7];
  size_t count = restart ? 7 : 6;
  stop = false;
  if (rcutils_logging_initialize_with_allocator(allocator) != RCUTILS_RET_OK) {return 1;}
  for (size_t i = 0; i < count; ++i) {pthread_create(&threads[i], NULL, roles[i], (void *)(i + 1));}
  sleep((unsigned)seconds);
  stop = true;
  for (size_t i = 0; i < count; ++i) {pthread_join(threads[i], NULL);}
  int ret = rcutils_logging_shutdown();
  printf("%s: 判定 %ld ログ %ld 書き込み %ld 作り直し %ld 解放し忘れ %ld\n", what,
    atomic_exchange(&checks, 0), atomic_exchange(&logs, 0), atomic_exchange(&stored, 0), atomic_exchange(&restarts, 0),
    (long)blocks);
  return ret != RCUTILS_RET_OK || blocks != 0;
}

int main(int argc, char ** argv)
{
  int seconds = argc > 1 ? atoi(argv[1]) : 5;
  int failed = phase("読み書きを同時に", seconds, false);
  return phase("さらに終了と初期化をくり返す", seconds, true) || failed;
}
