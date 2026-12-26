// 上流にある不具合の再現。docs/DEVIATIONS.md の「直したバグ」のうち、外から観測できるものを1つずつ試す。
// 使い方: rcl <項目名>   直っていれば "ok"、上流の不具合が出れば "bug: ..." を出す（クラッシュもありうる）。
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <rcl/rcl.h>
#include <rcl/arguments.h>
#include <rcl/error_handling.h>
#include <rcl/expand_topic_name.h>
#include <rcl/log_level.h>
#include <rcl/security.h>
#include <rcutils/logging.h>

#define OK(call) \
  do { \
    if ((call) != RCL_RET_OK) { \
      printf("unexpected failure: %s: %s\n", #call, rcl_get_error_string().str); \
      exit(2); \
    } \
  } while (0)

static rcl_context_t context;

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
static rcl_allocator_t counting(struct counter * c)
{
  *c = (struct counter) {0, 0, INT64_MAX};
  return (rcl_allocator_t) {count_alloc, count_free, count_realloc, count_calloc, c};
}

// 周期 INT64_MAX のタイマーと 20ms のタイマーを同時に待つ。20ms で起きるはず。
static void timer_max_period(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  rcl_clock_t clock;
  OK(rcl_clock_init(RCL_STEADY_TIME, &clock, &allocator));
  rcl_timer_t timers[2] = {rcl_get_zero_initialized_timer(), rcl_get_zero_initialized_timer()};
  OK(rcl_timer_init2(&timers[0], &clock, &context, INT64_MAX, NULL, allocator, true));
  OK(rcl_timer_init2(&timers[1], &clock, &context, 20000000, NULL, allocator, true));
  rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&set, 0, 0, 2, 0, 0, 0, &context, allocator));
  OK(rcl_wait_set_add_timer(&set, &timers[0], NULL));
  OK(rcl_wait_set_add_timer(&set, &timers[1], NULL));
  int64_t start, end;
  OK(rcl_clock_get_now(&clock, &start));
  OK(rcl_wait(&set, 1000000000));
  OK(rcl_clock_get_now(&clock, &end));
  long elapsed = (end - start) / 1000000;
  if (elapsed > 500) {printf("bug: 20 ms timer woke after %ld ms\n", elapsed);} else {puts("ok");}
}

// rcl_wait_set_clear を挟まずに待つ。周期0なのでタイマーは毎回残り、guard condition も毎回起こすので
// rmw 側の配列も null にならない。
static void repeated_wait(void)
{
  struct counter counter;
  rcl_allocator_t allocator = counting(&counter);
  rcl_clock_t clock;
  OK(rcl_clock_init(RCL_STEADY_TIME, &clock, &allocator));
  rcl_timer_t timer = rcl_get_zero_initialized_timer();
  OK(rcl_timer_init2(&timer, &clock, &context, 0, NULL, allocator, true));
  rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&set, 0, 0, 1, 0, 0, 0, &context, allocator));
  OK(rcl_wait_set_add_timer(&set, &timer, NULL));
  for (int i = 0; i < 64; i++) {
    OK(rcl_timer_reset(&timer));
    if (rcl_wait(&set, 0) != RCL_RET_OK) {rcl_reset_error();}
  }
  OK(rcl_wait_set_fini(&set));
  puts(overrun ? "bug: wrote outside the array" : "ok");
}

static void resize_failure(void)
{
  struct counter counter;
  rcl_allocator_t allocator = counting(&counter);
  long worst = 0;
  for (long fail = 1; fail < 14; fail++) {
    counter = (struct counter) {0, 0, INT64_MAX};
    rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
    OK(rcl_wait_set_init(&set, 1, 1, 1, 1, 1, 1, &context, allocator));
    counter.fail_after = counter.calls + fail - 1;
    if (rcl_wait_set_resize(&set, 2, 2, 2, 2, 2, 2) != RCL_RET_OK) {rcl_reset_error();}
    OK(rcl_wait_set_fini(&set));
    if (counter.live > worst) {worst = counter.live;}
  }
  if (worst) {printf("bug: %ld blocks leaked\n", worst);} else {puts("ok");}
}

static void init_failure(void)
{
  struct counter counter;
  rcl_allocator_t allocator = counting(&counter);
  long worst = 0;
  for (long fail = 1; fail < 14; fail++) {
    counter = (struct counter) {0, 0, fail};
    rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
    if (rcl_wait_set_init(&set, 1, 1, 1, 1, 1, 1, &context, allocator) == RCL_RET_OK) {
      OK(rcl_wait_set_fini(&set));
    } else {
      rcl_reset_error();
    }
    if (counter.live > worst) {worst = counter.live;}
  }
  if (worst) {printf("bug: %ld blocks leaked\n", worst);} else {puts("ok");}
}

static rcl_guard_condition_t shared;
static void * wait_loop(void * result)
{
  rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&set, 0, 1, 0, 0, 0, 0, &context, rcl_get_default_allocator()));
  long failures = 0;
  for (int i = 0; i < 100000; i++) {
    OK(rcl_wait_set_clear(&set));
    OK(rcl_wait_set_add_guard_condition(&set, &shared, NULL));
    if (rcl_wait(&set, 0) == RCL_RET_WAIT_SET_INVALID) {
      failures++;
      rcl_reset_error();
    }
  }
  *(long *)result = failures;
  return NULL;
}
static void concurrent_wait(void)
{
  shared = rcl_get_zero_initialized_guard_condition();
  OK(rcl_guard_condition_init(&shared, &context, rcl_guard_condition_get_default_options()));
  pthread_t threads[4];
  long failures[4] = {0}, total = 0;
  for (int i = 0; i < 4; i++) {pthread_create(&threads[i], NULL, wait_loop, &failures[i]);}
  for (int i = 0; i < 4; i++) {
    pthread_join(threads[i], NULL);
    total += failures[i];
  }
  if (total) {
    printf("bug: %ld of 400000 waits failed with 'added multiple times'\n", total);
  } else {
    puts("ok");
  }
}

static void event_on_null_publisher(void)
{
  rcl_event_t event = rcl_get_zero_initialized_event();
  rcl_publisher_t publisher = rcl_get_zero_initialized_publisher();
  rcl_ret_t ret = rcl_publisher_event_init(&event, &publisher, RCL_PUBLISHER_OFFERED_DEADLINE_MISSED);
  puts(ret == RCL_RET_INVALID_ARGUMENT ? "ok" : "bug: accepted");
}

static void reset_callback_on_null_timer(void)
{
  rcl_timer_t timer = rcl_get_zero_initialized_timer();
  rcl_ret_t ret = rcl_timer_set_on_reset_callback(&timer, NULL, NULL);
  puts(ret == RCL_RET_TIMER_INVALID ? "ok" : "bug: accepted");
}

static void log_levels_copy(void)
{
  struct counter counter;
  rcl_allocator_t allocator = counting(&counter);
  rcl_log_levels_t source = rcl_get_zero_initialized_log_levels(), copy = source;
  OK(rcl_log_levels_init(&source, &allocator, 4));
  OK(rcl_log_levels_add_logger_setting(&source, "one", 10));
  OK(rcl_log_levels_copy(&source, &copy));
  OK(rcl_log_levels_add_logger_setting(&copy, "two", 20));
  OK(rcl_log_levels_add_logger_setting(&copy, "three", 20));
  OK(rcl_log_levels_fini(&copy));
  puts(overrun ? "bug: wrote outside the array" : "ok");
}

// 読めないページの直前に置いた領域。1バイトでも先を読むと落ちる。
static char * before_unmapped_page(size_t size)
{
  long page = sysconf(_SC_PAGESIZE);
  char * pages = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  mprotect(pages + page, page, PROT_NONE);
  return pages + page - size;
}

static void deprecated_remap_at_end(void)
{
  const char ** argv = (const char **)before_unmapped_page(sizeof(char *));
  argv[0] = "a:=b";
  rcl_arguments_t arguments = rcl_get_zero_initialized_arguments();
  (void)rcutils_logging_set_logger_level("rcl", RCUTILS_LOG_SEVERITY_DEBUG);
  OK(rcl_parse_arguments(1, argv, rcl_get_default_allocator(), &arguments));
  puts("ok");
}

static void empty_enclave(void)
{
  setenv("ROS_SECURITY_KEYSTORE", "/tmp", 1);
  rcl_allocator_t allocator = rcl_get_default_allocator();
  puts(rcl_get_secure_root(before_unmapped_page(1), &allocator) ? "bug: found" : "ok");
}

static void brace_in_substitution(void)
{
  rcutils_string_map_t map = rcutils_get_zero_initialized_string_map();
  OK(rcutils_string_map_init(&map, 0, rcutils_get_default_allocator()));
  OK(rcutils_string_map_set(&map, "x", "}"));
  char * name = NULL;
  rcl_ret_t ret =
    rcl_expand_topic_name("/{x}/{node}/foo", "n", "/", &map, rcl_get_default_allocator(), &name);
  if (ret == RCL_RET_OK && !strcmp(name, "/}/n/foo")) {puts("ok");} else {printf("bug: returned %d\n", ret);}
}

static void arguments_copy_out_of_memory(void)
{
  struct counter counter;
  rcl_allocator_t allocator = counting(&counter);
  const char * argv[] = {"exe", "--ros-args", "-p", "x:=1"};
  rcl_arguments_t source = rcl_get_zero_initialized_arguments();
  OK(rcl_parse_arguments(4, argv, allocator, &source));
  for (long fail = 0; fail < 100; fail++) {
    rcl_arguments_t copy = rcl_get_zero_initialized_arguments();
    counter.fail_after = counter.calls + fail;
    rcl_ret_t ret = rcl_arguments_copy(&source, &copy);
    counter.fail_after = INT64_MAX;
    if (ret != RCL_RET_OK) {
      rcl_reset_error();
      continue;
    }
    rcl_params_t * overrides = NULL;
    OK(rcl_arguments_get_param_overrides(&copy, &overrides));
    puts(overrides ? "ok" : "bug: parameter overrides silently lost");
    return;
  }
}

static const struct {const char * name; void (* run)(void);} CASES[] = {
  {"timer_max_period", timer_max_period},
  {"repeated_wait", repeated_wait},
  {"resize_failure", resize_failure},
  {"init_failure", init_failure},
  {"concurrent_wait", concurrent_wait},
  {"event_on_null_publisher", event_on_null_publisher},
  {"reset_callback_on_null_timer", reset_callback_on_null_timer},
  {"log_levels_copy", log_levels_copy},
  {"deprecated_remap_at_end", deprecated_remap_at_end},
  {"empty_enclave", empty_enclave},
  {"brace_in_substitution", brace_in_substitution},
  {"arguments_copy_out_of_memory", arguments_copy_out_of_memory},
};

int main(int argc, char ** argv)
{
  if (argc < 2) {
    for (size_t i = 0; i < sizeof(CASES) / sizeof(*CASES); i++) {puts(CASES[i].name);}
    return 0;
  }
  rcl_init_options_t options = rcl_get_zero_initialized_init_options();
  OK(rcl_init_options_init(&options, rcl_get_default_allocator()));
  context = rcl_get_zero_initialized_context();
  OK(rcl_init(0, NULL, &options, &context));
  for (size_t i = 0; i < sizeof(CASES) / sizeof(*CASES); i++) {
    if (!strcmp(CASES[i].name, argv[1])) {CASES[i].run();}
  }
  return 0;
}
