// 上流にある不具合の再現。docs/DEVIATIONS.md の「直したバグ」のうち、外から観測できるものを1つずつ試す。
// 使い方: rmw <項目名>   直っていれば "ok"、上流の不具合が出れば "bug: ..." を出す（クラッシュもありうる）。
// libs: -lrmw -lrmw_implementation -lrcutils
#include <rmw/message_sequence.h>
#include <rmw/rmw.h>
#include <rmw/service_endpoint_info.h>
#include <rmw/subscription_content_filter_options.h>
#include <rmw/topic_endpoint_info.h>
#include <rmw/topic_endpoint_info_array.h>
#include <rmw/validate_namespace.h>
#include "common.h"

static rcutils_allocator_t standard;

static void expect(rmw_ret_t actual, rmw_ret_t expected)
{
  if (actual == expected) {puts("ok");} else {printf("bug: returned %d\n", actual);}
}

static void namespace_with_size(void)
{
  int result = -1;
  size_t at = 0;
  OK(rmw_validate_namespace_with_size("/ok/bad-part", 3, &result, &at));
  puts(result == RMW_NAMESPACE_VALID ? "ok" : "bug: read past the given size");
}

static void short_gids(void)
{
  rmw_service_endpoint_info_t info = rmw_get_zero_initialized_service_endpoint_info();
  // 並びの間隔は size に関係なく16バイト。2件目は4バイトで終わる。
  uint8_t * gids = (uint8_t *)before_unmapped_page(RMW_GID_STORAGE_SIZE + 4);
  OK(rmw_service_endpoint_info_set_gids(&info, gids, 2, 4, &standard));
  puts("ok");
}

static void null_gids(void)
{
  rmw_service_endpoint_info_t info = rmw_get_zero_initialized_service_endpoint_info();
  expect(
    rmw_service_endpoint_info_set_gids(&info, NULL, 1, 16, &standard), RMW_RET_INVALID_ARGUMENT);
}

static void null_gid(void)
{
  rmw_topic_endpoint_info_t info = rmw_get_zero_initialized_topic_endpoint_info();
  expect(rmw_topic_endpoint_info_set_gid(&info, NULL, 16), RMW_RET_INVALID_ARGUMENT);
}

static void qos_without_allocator(void)
{
  rmw_service_endpoint_info_t info = rmw_get_zero_initialized_service_endpoint_info();
  rmw_qos_profile_t qos;
  memset(&qos, 0, sizeof(qos));
  expect(
    rmw_service_endpoint_info_set_qos_profiles(&info, &qos, 1, NULL), RMW_RET_INVALID_ARGUMENT);
}

static void copy_filter_onto_itself(void)
{
  rmw_subscription_content_filter_options_t options =
    rmw_get_zero_initialized_content_filter_options();
  const char * parameters[] = {"1"};
  OK(rmw_subscription_content_filter_options_init("x = %0", 1, parameters, &standard, &options));
  OK(rmw_subscription_content_filter_options_copy(&options, &standard, &options));
  puts(options.filter_expression && !strcmp(options.filter_expression, "x = %0") ? "ok" : "bug: lost");
}

static void message_sequence_overflow(void)
{
  rmw_message_sequence_t sequence = rmw_get_zero_initialized_message_sequence();
  size_t size = (SIZE_MAX / sizeof(void *)) + 2;
  expect(rmw_message_sequence_init(&sequence, size, &standard), RMW_RET_BAD_ALLOC);
}

static void endpoint_array_overflow(void)
{
  rmw_topic_endpoint_info_array_t array = rmw_get_zero_initialized_topic_endpoint_info_array();
  size_t size = SIZE_MAX / sizeof(rmw_topic_endpoint_info_t) + 2;
  expect(
    rmw_topic_endpoint_info_array_init_with_size(&array, size, &standard), RMW_RET_BAD_ALLOC);
}

static void * first_call(void * barrier)
{
  pthread_barrier_wait(barrier);
  for (int i = 0; i < 50; i++) {
    const char * name = rmw_get_implementation_identifier();
    if (!name || !strstr(name, "rmw_") || !rmw_get_serialization_format()) {return barrier;}
  }
  return NULL;
}

// 最初の呼び出しは1プロセスに1回しか試せないので、子プロセスで繰り返す。
static void concurrent_first_call(void)
{
  int failures = 0;
  for (int round = 0; round < 400; round++) {
    pid_t child = fork();
    if (child == 0) {
      pthread_barrier_t barrier;
      pthread_t threads[16];
      pthread_barrier_init(&barrier, NULL, 16);
      for (int i = 0; i < 16; i++) {pthread_create(&threads[i], NULL, first_call, &barrier);}
      void * failed = NULL;
      for (int i = 0; i < 16; i++) {
        void * result;
        pthread_join(threads[i], &result);
        if (result) {failed = result;}
      }
      _exit(failed ? 1 : 0);
    }
    int status;
    waitpid(child, &status, 0);
    failures += status != 0;
  }
  if (!failures) {puts("ok");} else {printf("bug: %d of 400 processes failed\n", failures);}
}

static const case_t CASES[] = {
  {"namespace_with_size", namespace_with_size},
  {"short_gids", short_gids},
  {"null_gids", null_gids},
  {"null_gid", null_gid},
  {"qos_without_allocator", qos_without_allocator},
  {"copy_filter_onto_itself", copy_filter_onto_itself},
  {"message_sequence_overflow", message_sequence_overflow},
  {"endpoint_array_overflow", endpoint_array_overflow},
  {"concurrent_first_call", concurrent_first_call},
};

int main(int argc, char ** argv)
{
  (void)argc;
  standard = rcutils_get_default_allocator();
  RUN_CASE(CASES, argv[1]);
  return 0;
}
