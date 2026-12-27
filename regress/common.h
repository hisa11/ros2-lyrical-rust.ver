// 再現プログラムの共通部。
#pragma once
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <rcutils/allocator.h>
#include <rcutils/error_handling.h>
#include <rcutils/logging.h>

#define OK(call) \
  do { \
    if ((call) != 0) { \
      printf("unexpected failure: %s: %s\n", #call, rcutils_get_error_string().str); \
      exit(2); \
    } \
  } while (0)

typedef struct {const char * name; void (* run)(void);} case_t;

// 引数なしなら項目名の一覧を出し、あればその項目だけ実行する。
static inline void run_case(const case_t * cases, size_t count, const char * name)
{
  for (size_t i = 0; i < count; i++) {
    if (!name) {puts(cases[i].name);} else if (!strcmp(cases[i].name, name)) {cases[i].run();}
  }
}
#define RUN_CASE(cases, name) run_case(cases, sizeof(cases) / sizeof(*cases), name)

// 確保した領域を数えるアロケータ。fail_after 回目以降の確保は失敗させる。
struct counter {long live, calls, fail_after;};
// 各領域の前に大きさ、後ろに見張りの 0xA5 を GUARD バイト置き、範囲外への書き込みを調べる。
#define GUARD 4096
static bool overrun;
static void check(char * block)
{
  size_t size = *(size_t *)block;
  for (size_t i = 0; i < GUARD; i++) {overrun |= (unsigned char)block[16 + size + i] != 0xA5;}
}
static void * count_alloc(size_t size, void * state)
{
  struct counter * c = state;
  if (++c->calls > c->fail_after) {return NULL;}
  c->live++;
  char * block = malloc(16 + size + GUARD);
  *(size_t *)block = size;
  memset(block + 16 + size, 0xA5, GUARD);
  return block + 16;
}
static void count_free(void * pointer, void * state)
{
  if (!pointer) {return;}
  ((struct counter *)state)->live--;
  check((char *)pointer - 16);
  free((char *)pointer - 16);
}
static void * count_realloc(void * pointer, size_t size, void * state)
{
  void * moved = count_alloc(size, state);
  if (moved && pointer) {
    size_t old = *(size_t *)((char *)pointer - 16);
    memcpy(moved, pointer, old < size ? old : size);
    count_free(pointer, state);
  }
  return moved;
}
static void * count_calloc(size_t n, size_t size, void * state)
{
  void * pointer = count_alloc(n * size, state);
  if (pointer) {memset(pointer, 0, n * size);}
  return pointer;
}
__attribute__((unused)) static rcutils_allocator_t counting(struct counter * c)
{
  *c = (struct counter) {0, 0, INT64_MAX};
  return (rcutils_allocator_t) {count_alloc, count_free, count_realloc, count_calloc, c};
}

// 読めないページの直前に置いた領域。1バイトでも先を読むと落ちる。
__attribute__((unused)) static char * before_unmapped_page(size_t size)
{
  long page = sysconf(_SC_PAGESIZE);
  char * pages = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  mprotect(pages + page, page, PROT_NONE);
  return pages + page - size;
}
