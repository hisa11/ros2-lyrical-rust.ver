// 上流にある不具合の再現。docs/DEVIATIONS.md の「直したバグ」のうち、外から観測できるものを1つずつ試す。
// 後ろのほうの項目は、上流は正しいが移植の途中で一度壊したもの。
// 使い方: rcutils <項目名>   直っていれば "ok"、上流の不具合が出れば "bug: ..." を出す（クラッシュもありうる）。
// libs: -lrcutils
#include <signal.h>
#include <sys/time.h>
#include <rcutils/cmdline_parser.h>
#include <rcutils/filesystem.h>
#include <rcutils/process.h>
#include <rcutils/repl_str.h>
#include <rcutils/types/char_array.h>
#include <rcutils/types/hash_map.h>
#include <rcutils/types/string_array.h>
#include <rcutils/types/string_map.h>
#include "common.h"

static rcutils_allocator_t standard;

static void * change_levels(void * seed)
{
  char name[32];
  for (int i = 0; i < 100000; i++) {
    snprintf(name, sizeof(name), "logger%ld.%d", (long)seed, i % 500);
    if (rcutils_logging_set_logger_level(name, RCUTILS_LOG_SEVERITY_WARN) != 0) {
      rcutils_reset_error();
    }
    if (rcutils_logging_logger_is_enabled_for(name, RCUTILS_LOG_SEVERITY_DEBUG)) {puts("bug: enabled");}
  }
  return NULL;
}

static void concurrent_logger_levels(void)
{
  OK(rcutils_logging_initialize());
  pthread_t threads[4];
  for (long i = 0; i < 4; i++) {pthread_create(&threads[i], NULL, change_levels, (void *)i);}
  for (int i = 0; i < 4; i++) {pthread_join(threads[i], NULL);}
  puts("ok");
}

static const char * formatted(const char * format)
{
  static char result[1024];
  setenv("RCUTILS_CONSOLE_OUTPUT_FORMAT", format, 1);
  OK(rcutils_logging_initialize());
  rcutils_char_array_t output = rcutils_get_zero_initialized_char_array();
  OK(rcutils_char_array_init(&output, 64, &standard));
  OK(rcutils_logging_format_message(NULL, RCUTILS_LOG_SEVERITY_INFO, "n", 0, "hi", &output));
  snprintf(result, sizeof(result), "%s", output.buffer);
  OK(rcutils_char_array_fini(&output));
  OK(rcutils_logging_shutdown());
  return result;
}

static void expect_string(const char * actual, const char * expected)
{
  if (actual && !strcmp(actual, expected)) {puts("ok"); return;}
  printf("bug: '");
  for (const char * c = actual ? actual : "(null)"; *c; c++) {
    printf(*c >= ' ' && *c <= '~' ? "%c" : "\\x%02x", (unsigned char)*c);
  }
  puts("'");
}

static void unknown_escape(void) {expect_string(formatted("ab\\qcd {message}"), "ab\\qcd hi");}
static void escape_at_end(void) {expect_string(formatted("{message} \\q"), "hi \\q");}
static void shorter_format(void)
{
  (void)formatted("{message} a long format");
  expect_string(formatted("{message}"), "hi");
}

static void severity_out_of_range(void)
{
  OK(rcutils_logging_initialize());
  rcutils_char_array_t output = rcutils_get_zero_initialized_char_array();
  OK(rcutils_char_array_init(&output, 64, &standard));
  rcutils_ret_t ret = rcutils_logging_format_message(NULL, 1 << 24, "n", 0, "hi", &output);
  puts(ret == RCUTILS_RET_ERROR ? "ok" : "bug: accepted");
}

static void char_array_resize_failure(void)
{
  struct counter counter;
  rcutils_allocator_t allocator = counting(&counter);
  rcutils_char_array_t array = rcutils_get_zero_initialized_char_array();
  OK(rcutils_char_array_init(&array, 8, &allocator));
  strcpy(array.buffer, "text");
  counter.fail_after = counter.calls;
  if (rcutils_char_array_resize(&array, 64) == RCUTILS_RET_OK) {puts("resize succeeded"); return;}
  rcutils_reset_error();
  counter.fail_after = INT64_MAX;
  if (!array.buffer || strcmp(array.buffer, "text")) {puts("bug: contents lost"); return;}
  OK(rcutils_char_array_fini(&array));
  puts(counter.live == 0 ? "ok" : "bug: leaked or freed twice");
}

static size_t hash_int(const void * key) {return *(const int *)key;}
static int compare_int(const void * a, const void * b) {return *(const int *)a - *(const int *)b;}

static void hash_map_growth_failure(void)
{
  struct counter counter;
  rcutils_allocator_t allocator = counting(&counter);
  long most = 0;
  for (long fail = 0; fail < 40; fail++) {
    rcutils_hash_map_t map = rcutils_get_zero_initialized_hash_map();
    counter = (struct counter) {0, 0, INT64_MAX};
    OK(rcutils_hash_map_init(
        &map, 2, sizeof(int), sizeof(int), hash_int, compare_int, &allocator));
    counter.fail_after = counter.calls + fail;
    for (int key = 0; key < 4; key++) {
      if (rcutils_hash_map_set(&map, &key, &key) != RCUTILS_RET_OK) {rcutils_reset_error();}
    }
    counter.fail_after = INT64_MAX;
    OK(rcutils_hash_map_fini(&map));
    most = counter.live > most ? counter.live : most;
  }
  if (most == 0) {puts("ok");} else {printf("bug: %ld blocks leaked\n", most);}
}

static void string_map_getn(void)
{
  rcutils_string_map_t map = rcutils_get_zero_initialized_string_map();
  OK(rcutils_string_map_init(&map, 0, standard));
  OK(rcutils_string_map_set(&map, "foobar", "value"));
  const char * value = rcutils_string_map_getn(&map, "foobar", 3);
  puts(value ? "bug: the first 3 bytes matched the key 'foobar'" : "ok");
}

static void string_map_shrink(void)
{
  rcutils_string_map_t map = rcutils_get_zero_initialized_string_map();
  OK(rcutils_string_map_init(&map, 3, standard));
  OK(rcutils_string_map_set(&map, "a", "1"));
  OK(rcutils_string_map_set(&map, "b", "2"));
  OK(rcutils_string_map_set(&map, "c", "3"));
  OK(rcutils_string_map_unset(&map, "a"));
  OK(rcutils_string_map_reserve(&map, 2));
  puts(rcutils_string_map_get(&map, "c") ? "ok" : "bug: key 'c' lost");
}

static int * exits;
static void count_exit(void) {++*exits;}
static void child_exec_failure(void)
{
  exits = mmap(NULL, sizeof(int), PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
  atexit(count_exit);
  rcutils_string_array_t arguments = rcutils_get_zero_initialized_string_array();
  OK(rcutils_string_array_init(&arguments, 1, &standard));
  arguments.data[0] = strdup("/nonexistent/program");
  rcutils_process_t * process = rcutils_start_process(&arguments, &standard);
  if (!process) {puts("could not start"); return;}
  sleep(1);
  puts(*exits ? "bug: the child ran the parent's atexit handler" : "ok");
}

static void process_allocator_state(void)
{
  static struct counter counter;
  rcutils_allocator_t allocator = counting(&counter);
  rcutils_string_array_t arguments = rcutils_get_zero_initialized_string_array();
  OK(rcutils_string_array_init(&arguments, 1, &standard));
  arguments.data[0] = strdup("true");
  rcutils_process_t * process = rcutils_start_process(&arguments, &allocator);
  if (!process) {puts("bug: allocator called with a wrong state pointer"); return;}
  puts(counter.live == 1 ? "ok" : "bug: freed with a wrong state pointer");
}

static void * initialize(void * barrier)
{
  pthread_barrier_wait(barrier);
  if (rcutils_logging_initialize() != RCUTILS_RET_OK) {rcutils_reset_error();}
  if (rcutils_logging_set_logger_level("a", RCUTILS_LOG_SEVERITY_WARN) != 0) {rcutils_reset_error();}
  return NULL;
}

static void concurrent_initialize(void)
{
  int lost = 0;
  for (int round = 0; round < 3000; round++) {
    pthread_barrier_t barrier;
    pthread_t threads[4];
    pthread_barrier_init(&barrier, NULL, 4);
    for (int i = 0; i < 4; i++) {pthread_create(&threads[i], NULL, initialize, &barrier);}
    for (int i = 0; i < 4; i++) {pthread_join(threads[i], NULL);}
    lost += rcutils_logging_get_logger_level("a") != RCUTILS_LOG_SEVERITY_WARN;
    OK(rcutils_logging_shutdown());
    pthread_barrier_destroy(&barrier);
  }
  if (!lost) {puts("ok");} else {printf("bug: level lost in %d of 3000 rounds\n", lost);}
}

static void replace_empty(void)
{
  char * result = rcutils_repl_str("text", "", "x", &standard);
  expect_string(result, "text");
}

static void join_long_path(void)
{
  char left[3000];
  memset(left, 'a', sizeof(left) - 1);
  left[sizeof(left) - 1] = 0;
  char * path = rcutils_join_path(left, "b", standard);
  size_t length = path ? strlen(path) : 0;
  if (length == sizeof(left) + 1) {puts("ok");} else {printf("bug: cut to %zu bytes\n", length);}
}

static void option_in_empty_range(void)
{
  char ** end = (char **)before_unmapped_page(0);
  puts(rcutils_cli_get_option(end, end, "-x") ? "bug: found" : "ok");
}

static volatile bool stop;
static void * keep_changing_levels(void * unused)
{
  (void)unused;
  while (!stop) {
    if (rcutils_logging_set_logger_level("s", RCUTILS_LOG_SEVERITY_WARN) != 0) {abort();}
  }
  return NULL;
}

// 他のスレッドがロックを持っているときに fork しても、子でログの設定ができる。
static void fork_while_changing_levels(void)
{
  OK(rcutils_logging_initialize());
  pthread_t thread;
  pthread_create(&thread, NULL, keep_changing_levels, NULL);
  int hung = 0;
  for (int i = 0; i < 300 && !hung; i++) {
    pid_t child = fork();
    if (child == 0) {
      alarm(2);
      rcutils_logging_set_default_logger_level(RCUTILS_LOG_SEVERITY_WARN);
      _exit(rcutils_logging_shutdown());
    }
    int status;
    waitpid(child, &status, 0);
    hung += WIFSIGNALED(status);
  }
  stop = true;
  pthread_join(thread, NULL);
  puts(hung ? "bug: child hung" : "ok");
}

static void * logging_allocate(size_t size, void * state)
{
  static bool inside;
  if (!inside) {
    inside = true;
    rcutils_log(NULL, RCUTILS_LOG_SEVERITY_INFO, "allocator", "allocating %zu", size);
    inside = false;
  }
  return standard.allocate(size, state);
}
static void * logging_zero_allocate(size_t count, size_t size, void * state)
{
  void * pointer = logging_allocate(count * size, state);
  return pointer ? memset(pointer, 0, count * size) : NULL;
}

// 初期化の途中でアロケータがログを出しても止まらない。
static void allocator_that_logs(void)
{
  rcutils_allocator_t allocator = standard;
  allocator.allocate = logging_allocate;
  allocator.zero_allocate = logging_zero_allocate;
  alarm(5);
  puts(rcutils_logging_initialize_with_allocator(allocator) == 0 ? "ok" : "bug: failed");
}

// 本文に終端が入ったら、そこまでを出す。
static void terminator_in_message(void)
{
  char text[256] = "";
  int ends[2];
  if (pipe(ends) != 0 || dup2(ends[1], STDERR_FILENO) < 0) {return;}
  setenv("RCUTILS_CONSOLE_OUTPUT_FORMAT", "<{message}>", 1);
  rcutils_log(NULL, RCUTILS_LOG_SEVERITY_INFO, "name", "a%cb", 0);
  puts(read(ends[0], text, sizeof(text)) == 4 && !strcmp(text, "<a>\n") ? "ok" : "bug: printed past the end");
}

static void shut_down_and_exit(int number)
{
  (void)number;
  (void)!rcutils_logging_shutdown();
  _exit(0);
}

// ロガーのレベルを読んでいる最中に割り込んだハンドラが、ログを終了する。子プロセスで60回。
static void shutdown_from_signal_while_reading(void)
{
  OK(rcutils_logging_initialize());
  OK(rcutils_logging_set_logger_level("a.b.c", RCUTILS_LOG_SEVERITY_WARN));
  signal(SIGALRM, shut_down_and_exit);
  int stuck = 0;
  for (int i = 0; i < 60 && stuck < 3; i++) {
    pid_t child = fork();
    if (child == 0) {
      struct itimerval once = {{0, 0}, {0, 200 + i % 100}};
      setitimer(ITIMER_REAL, &once, NULL);
      for (;;) {(void)rcutils_logging_get_logger_effective_level("a.b.c.d.e.f");}
    }
    int waited = 0;
    while (waitpid(child, NULL, WNOHANG) == 0 && waited++ < 2000) {usleep(1000);}
    if (waited > 2000) {
      stuck++;
      kill(child, SIGKILL);
      waitpid(child, NULL, 0);
    }
  }
  puts(stuck ? "bug: never returned" : "ok");
}

static const case_t CASES[] = {
  {"concurrent_logger_levels", concurrent_logger_levels},
  {"unknown_escape", unknown_escape},
  {"escape_at_end", escape_at_end},
  {"shorter_format", shorter_format},
  {"severity_out_of_range", severity_out_of_range},
  {"char_array_resize_failure", char_array_resize_failure},
  {"hash_map_growth_failure", hash_map_growth_failure},
  {"string_map_getn", string_map_getn},
  {"string_map_shrink", string_map_shrink},
  {"child_exec_failure", child_exec_failure},
  {"process_allocator_state", process_allocator_state},
  {"concurrent_initialize", concurrent_initialize},
  {"replace_empty", replace_empty},
  {"join_long_path", join_long_path},
  {"option_in_empty_range", option_in_empty_range},
  {"fork_while_changing_levels", fork_while_changing_levels},
  {"allocator_that_logs", allocator_that_logs},
  {"terminator_in_message", terminator_in_message},
  {"shutdown_from_signal_while_reading", shutdown_from_signal_while_reading},
};

int main(int argc, char ** argv)
{
  (void)argc;
  standard = rcutils_get_default_allocator();
  RUN_CASE(CASES, argv[1]);
  return 0;
}
