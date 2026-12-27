// 上流にある不具合の再現。docs/DEVIATIONS.md の「直したバグ」のうち、外から観測できるものを1つずつ試す。
// 後ろのほうの項目は、上流は正しいが移植の途中で一度壊したもの。
// 使い方: rcl <項目名>   直っていれば "ok"、上流の不具合が出れば "bug: ..." を出す（クラッシュもありうる）。
// libs: -lrcl -lrcutils -lrmw -lrcl_yaml_param_parser -lrcl_interfaces__rosidl_generator_c -lrcl_interfaces__rosidl_typesupport_c
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdatomic.h>
#include <rcl/rcl.h>
#include <rcl/arguments.h>
#include <rcl/error_handling.h>
#include <rcl/expand_topic_name.h>
#include <rcl/graph.h>
#include <rcl/log_level.h>
#include <rcl/logging.h>
#include <rcl/logging_rosout.h>
#include <rcl/security.h>
#include <rcl_interfaces/msg/log.h>
#include <rcutils/logging_macros.h>
#include <rmw/rmw.h>
#include "common.h"

static rcl_context_t context;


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

static void deprecated_remap_at_end(void)
{
  const char ** argv = (const char **)before_unmapped_page(sizeof(char *));
  argv[0] = "a:=b";
  rcl_arguments_t arguments = rcl_get_zero_initialized_arguments();
  OK(rcutils_logging_set_logger_level("rcl", RCUTILS_LOG_SEVERITY_DEBUG));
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

static rcl_node_t make_node(const char * name)
{
  rcl_node_t node = rcl_get_zero_initialized_node();
  rcl_node_options_t options = rcl_node_get_default_options();
  OK(rcl_node_init(&node, name, "", &context, &options));
  return node;
}

static rcl_publisher_t late_publishers[2];
static void * publish_late(void * node)
{
  for (int i = 0; i < 2; i++) {
    usleep(300000);
    rcl_publisher_options_t options = rcl_publisher_get_default_options();
    late_publishers[i] = rcl_get_zero_initialized_publisher();
    OK(rcl_publisher_init(
        &late_publishers[i], node, ROSIDL_GET_MSG_TYPE_SUPPORT(rcl_interfaces, msg, Log),
        "/late", &options));
  }
  return NULL;
}

static void wait_for_publishers(void)
{
  rcl_node_t node = make_node("waiting");
  rcl_allocator_t allocator = rcl_get_default_allocator();
  pthread_t thread;
  pthread_create(&thread, NULL, publish_late, &node);
  struct timespec start, end;
  bool success = false;
  clock_gettime(CLOCK_MONOTONIC, &start);
  OK(rcl_wait_for_publishers(&node, &allocator, "/late", 2, RCUTILS_S_TO_NS(3), &success));
  clock_gettime(CLOCK_MONOTONIC, &end);
  pthread_join(thread, NULL);
  double seconds = end.tv_sec - start.tv_sec + (end.tv_nsec - start.tv_nsec) * 1e-9;
  if (success && seconds < 2) {puts("ok");} else {
    printf("bug: publishers were ready at 0.6 s, returned after %.1f s\n", seconds);
  }
}

static void init_options_after_fini(void)
{
  rcl_init_options_t options = rcl_get_zero_initialized_init_options();
  OK(rcl_init_options_init(&options, rcl_get_default_allocator()));
  OK(rcl_init_options_fini(&options));
  puts(options.impl ? "bug: impl points to freed memory" : "ok");
}

static void enclave_in_options(void)
{
  struct counter counter;
  rcl_allocator_t allocator = counting(&counter);
  rcl_init_options_t options = rcl_get_zero_initialized_init_options();
  OK(rcl_init_options_init(&options, allocator));
  rmw_init_options_t * rmw_options = rcl_init_options_get_rmw_init_options(&options);
  rmw_options->enclave = allocator.allocate(32, allocator.state);
  strcpy(rmw_options->enclave, "/some/enclave");
  rcl_context_t other = rcl_get_zero_initialized_context();
  OK(rcl_init(0, NULL, &options, &other));
  OK(rcl_shutdown(&other));
  OK(rcl_context_fini(&other));
  OK(rcl_init_options_fini(&options));
  if (counter.live == 0) {puts("ok");} else {printf("bug: %ld blocks leaked\n", counter.live);}
}

static void configure_with_empty_arguments(void)
{
  rcl_arguments_t arguments = rcl_get_zero_initialized_arguments();
  rcl_allocator_t allocator = rcl_get_default_allocator();
  rcl_ret_t ret = rcl_logging_configure(&arguments, &allocator);
  puts(ret == RCL_RET_INVALID_ARGUMENT ? "ok" : "bug: accepted");
}

static void rosout_same_node_name(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  rcl_node_t first = make_node("same"), second = make_node("same");
  OK(rcl_logging_rosout_init_publisher_for_node(&first));
  OK(rcl_logging_rosout_init_publisher_for_node(&second));
  OK(rcl_logging_rosout_fini_publisher_for_node(&second));
  OK(rcl_logging_rosout_fini_publisher_for_node(&first));
  size_t left = 0;
  OK(rcl_count_publishers(&first, "/rosout", &left));
  if (left == 0) {puts("ok");} else {printf("bug: %zu publishers left on /rosout\n", left);}
}

// rcl 自身のデバッグログが、破棄している途中のパブリッシャに流れる。
static void rosout_node_named_rcl(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  OK(rcutils_logging_set_logger_level("rcl", RCUTILS_LOG_SEVERITY_DEBUG));
  for (int i = 0; i < 10; i++) {
    rcl_node_t node = make_node("rcl");
    OK(rcl_logging_rosout_init_publisher_for_node(&node));
    OK(rcl_logging_rosout_add_sublogger("rcl", "child"));
    RCUTILS_LOG_INFO_NAMED("rcl.child", "hello");
    OK(rcl_logging_rosout_fini_publisher_for_node(&node));
    OK(rcl_node_fini(&node));
  }
  puts("ok");
}

static volatile bool stop_logging;
static void * keep_logging(void * unused)
{
  (void)unused;
  while (!stop_logging) {RCUTILS_LOG_INFO_NAMED("race.child3", "hello");}
  return NULL;
}

// rclcpp と rclpy は全体を mutex で囲むが、C API を直接使う側や両者の同居では囲まれない。
static void rosout_while_logging(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  rcl_node_t node = make_node("race");
  OK(rcl_logging_rosout_init_publisher_for_node(&node));
  pthread_t threads[3];
  for (int i = 0; i < 3; i++) {pthread_create(&threads[i], NULL, keep_logging, NULL);}
  char name[16];
  for (int round = 0; round < 300; round++) {
    for (int i = 0; i < 32; i++) {
      snprintf(name, sizeof(name), "child%d", i);
      OK(rcl_logging_rosout_add_sublogger("race", name));
    }
    for (int i = 0; i < 32; i++) {
      snprintf(name, sizeof(name), "child%d", i);
      OK(rcl_logging_rosout_remove_sublogger("race", name));
    }
  }
  stop_logging = true;
  for (int i = 0; i < 3; i++) {pthread_join(threads[i], NULL);}
  puts("ok");
}

// 先に登録したノードを登録し直してから全体を終える。
static void rosout_registered_again(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  rcl_node_t first = make_node("same"), second = make_node("same");
  OK(rcl_logging_rosout_init_publisher_for_node(&first));
  OK(rcl_logging_rosout_init_publisher_for_node(&second));
  OK(rcl_logging_rosout_fini_publisher_for_node(&second));
  OK(rcl_logging_rosout_init_publisher_for_node(&first));
  OK(rcl_logging_rosout_fini());
  size_t left = 0;
  OK(rcl_count_publishers(&first, "/rosout", &left));
  if (left == 0) {puts("ok");} else {printf("bug: %zu publishers left on /rosout\n", left);}
}

// パブリッシャの破棄を、番号順に決めた時間だけ引き延ばす。実行ファイルの定義が、共有ライブラリのものより先に使われる。
static int destroy_milliseconds[2];
static atomic_int destroys_started, destroys_running;
static void sleep_milliseconds(int milliseconds)
{
  nanosleep(&(struct timespec) {milliseconds / 1000, milliseconds % 1000 * 1000000L}, NULL);
}
rmw_ret_t rmw_destroy_publisher(rmw_node_t * node, rmw_publisher_t * publisher)
{
  rmw_ret_t (* original)(rmw_node_t *, rmw_publisher_t *);
  *(void **)&original = dlsym(RTLD_NEXT, "rmw_destroy_publisher");
  int number = atomic_fetch_add(&destroys_started, 1);
  destroys_running++;
  if (number < 2) {sleep_milliseconds(destroy_milliseconds[number]);}
  rmw_ret_t ret = original(node, publisher);
  destroys_running--;
  return ret;
}
static void wait_for_destroys(int count)
{
  while (destroys_started < count) {sleep_milliseconds(1);}
}
static void * finish_rosout(void * unused)
{
  (void)unused;
  OK(rcl_logging_rosout_fini());
  return NULL;
}
static void * finish_publisher_for_node(void * node)
{
  OK(rcl_logging_rosout_fini_publisher_for_node(node));
  puts(destroys_running ? "bug: returned while a publisher of the node was being destroyed" : "ok");
  return NULL;
}

// 2つのスレッドが同時に /rosout 全体を終えている間に、ノードを終える。
// 戻ったら呼び出し側はノードを解放するので、そのノードのパブリッシャの破棄が残っていてはいけない。
static void rosout_two_fini(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  rcl_node_t node = make_node("last");
  OK(rcl_logging_rosout_init_publisher_for_node(&node));
  destroy_milliseconds[0] = 300;
  pthread_t slow;
  pthread_create(&slow, NULL, finish_rosout, NULL);
  wait_for_destroys(1);
  OK(rcl_logging_rosout_fini());
  finish_publisher_for_node(&node);
  pthread_join(slow, NULL);
}

// 1つのノードのパブリッシャ2つを、ノードの終了と全体の終了が1つずつ破棄する。
static void rosout_two_publishers_of_node(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  rcl_node_t first = make_node("same"), second = make_node("same");
  OK(rcl_logging_rosout_init_publisher_for_node(&first));
  OK(rcl_logging_rosout_init_publisher_for_node(&second));
  OK(rcl_logging_rosout_fini_publisher_for_node(&second));
  OK(rcl_logging_rosout_init_publisher_for_node(&first));
  destroy_milliseconds[0] = 200;
  destroy_milliseconds[1] = 500;
  pthread_t node_thread, all_thread;
  pthread_create(&node_thread, NULL, finish_publisher_for_node, &first);
  wait_for_destroys(1);
  pthread_create(&all_thread, NULL, finish_rosout, NULL);
  pthread_join(node_thread, NULL);
  pthread_join(all_thread, NULL);
}

// 他のスレッドがログを出しているときに fork しても、子でログの設定ができる。
static void fork_while_logging(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  OK(rcl_logging_configure(&context.global_arguments, &allocator));
  rcl_node_t node = make_node("race");
  OK(rcl_logging_rosout_init_publisher_for_node(&node));
  pthread_t threads[2];
  for (int i = 0; i < 2; i++) {pthread_create(&threads[i], NULL, keep_logging, NULL);}
  int hung = 0;
  for (int i = 0; i < 400 && !hung; i++) {
    pid_t child = fork();
    if (child == 0) {
      alarm(2);
      _exit(rcl_logging_rosout_add_sublogger("race", "child"));
    }
    int status;
    waitpid(child, &status, 0);
    hung += WIFSIGNALED(status);
  }
  stop_logging = true;
  for (int i = 0; i < 2; i++) {pthread_join(threads[i], NULL);}
  puts(hung ? "bug: child hung" : "ok");
}

// 写した構造体も、中身が同じなら同じものとして断る。
static void wait_on_copies(void)
{
  rcl_guard_condition_t first = rcl_get_zero_initialized_guard_condition();
  OK(rcl_guard_condition_init(&first, &context, rcl_guard_condition_get_default_options()));
  rcl_guard_condition_t second = first;
  rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&set, 0, 2, 0, 0, 0, 0, &context, rcl_get_default_allocator()));
  OK(rcl_wait_set_add_guard_condition(&set, &first, NULL));
  OK(rcl_wait_set_add_guard_condition(&set, &second, NULL));
  puts(rcl_wait(&set, 0) == RCL_RET_WAIT_SET_INVALID ? "ok" : "bug: accepted");
}

static const char * logged_function;
static void remember_function(
  const rcutils_log_location_t * location, int severity, const char * name,
  rcutils_time_point_value_t timestamp, const char * format, va_list * args)
{
  (void)severity; (void)name; (void)timestamp; (void)format; (void)args;
  logged_function = location->function_name;
}

// ログの {function_name} は、上流のCの関数名のまま。
static void function_name_in_log(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  rcl_clock_t clock;
  OK(rcl_clock_init(RCL_STEADY_TIME, &clock, &allocator));
  OK(rcutils_logging_set_logger_level("rcl", RCUTILS_LOG_SEVERITY_DEBUG));
  rcutils_logging_set_output_handler(remember_function);
  rcl_timer_t timer = rcl_get_zero_initialized_timer();
  OK(rcl_timer_init2(&timer, &clock, &context, 1000, NULL, allocator, true));
  puts(logged_function && !strcmp(logged_function, "rcl_timer_init2") ? "ok" : "bug: different name");
}

static const case_t CASES[] = {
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
  {"wait_for_publishers", wait_for_publishers},
  {"init_options_after_fini", init_options_after_fini},
  {"enclave_in_options", enclave_in_options},
  {"configure_with_empty_arguments", configure_with_empty_arguments},
  {"rosout_same_node_name", rosout_same_node_name},
  {"rosout_node_named_rcl", rosout_node_named_rcl},
  {"rosout_while_logging", rosout_while_logging},
  {"rosout_registered_again", rosout_registered_again},
  {"rosout_two_fini", rosout_two_fini},
  {"rosout_two_publishers_of_node", rosout_two_publishers_of_node},
  {"fork_while_logging", fork_while_logging},
  {"wait_on_copies", wait_on_copies},
  {"function_name_in_log", function_name_in_log},
};

int main(int argc, char ** argv)
{
  if (argc > 1) {
    rcl_init_options_t options = rcl_get_zero_initialized_init_options();
    OK(rcl_init_options_init(&options, rcl_get_default_allocator()));
    context = rcl_get_zero_initialized_context();
    OK(rcl_init(0, NULL, &options, &context));
  }
  RUN_CASE(CASES, argv[1]);
  return 0;
}
