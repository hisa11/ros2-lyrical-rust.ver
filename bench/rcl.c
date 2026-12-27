// librcl の通信まわり。rmw はどちらの版でも同じ公式の .so を使う。
// libs: -lrcl -lrcutils -lrmw -lrosidl_runtime_c -lstd_msgs__rosidl_typesupport_c -lstd_msgs__rosidl_generator_c
#include <rcl/rcl.h>
#include <rcl/error_handling.h>
#include <std_msgs/msg/int64.h>
#include <std_srvs/srv/empty.h>
#include "common.h"

#define OK(call) \
  do { \
    if ((call) != RCL_RET_OK) { \
      fprintf(stderr, "%s: %s\n", #call, rcl_get_error_string().str); \
      exit(1); \
    } \
  } while (0)

enum {TIMERS = 20, SUBSCRIPTIONS = 20};

int main(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  rcl_init_options_t init_options = rcl_get_zero_initialized_init_options();
  OK(rcl_init_options_init(&init_options, allocator));
  rcl_context_t context = rcl_get_zero_initialized_context();
  OK(rcl_init(0, NULL, &init_options, &context));
  rcl_node_t node = rcl_get_zero_initialized_node();
  rcl_node_options_t node_options = rcl_node_get_default_options();
  OK(rcl_node_init(&node, "bench", "", &context, &node_options));

  const rosidl_message_type_support_t * type = ROSIDL_GET_MSG_TYPE_SUPPORT(std_msgs, msg, Int64);
  rcl_publisher_t publisher = rcl_get_zero_initialized_publisher();
  rcl_publisher_options_t publisher_options = rcl_publisher_get_default_options();
  publisher_options.qos.depth = 1;
  OK(rcl_publisher_init(&publisher, &node, type, "unmatched", &publisher_options));
  rcl_subscription_t subscriptions[SUBSCRIPTIONS];
  rcl_subscription_options_t subscription_options = rcl_subscription_get_default_options();
  for (int i = 0; i < SUBSCRIPTIONS; i++) {
    char name[32];
    snprintf(name, sizeof(name), "topic%d", i);
    subscriptions[i] = rcl_get_zero_initialized_subscription();
    OK(rcl_subscription_init(&subscriptions[i], &node, type, name, &subscription_options));
  }
  rcl_clock_t clock;
  OK(rcl_clock_init(RCL_STEADY_TIME, &clock, &allocator));
  rcl_clock_t ros_clock;
  OK(rcl_clock_init(RCL_ROS_TIME, &ros_clock, &allocator));
  rcl_timer_t timers[TIMERS];
  for (int i = 0; i < TIMERS; i++) {
    timers[i] = rcl_get_zero_initialized_timer();
    OK(rcl_timer_init2(&timers[i], &clock, &context, 1000000000000, NULL, allocator, true));
  }
  rcl_guard_condition_t guard = rcl_get_zero_initialized_guard_condition();
  OK(rcl_guard_condition_init(&guard, &context, rcl_guard_condition_get_default_options()));

  std_msgs__msg__Int64 message = {0};
  rmw_message_info_t info;
  rcl_ret_t ret;
  BENCH("publish_unmatched", OK(rcl_publish(&publisher, &message, NULL)));
  BENCH("take_empty", ret = rcl_take(&subscriptions[0], &message, &info, NULL));
  BENCH("publisher_is_valid", if (!rcl_publisher_is_valid(&publisher)) {abort();});
  int64_t now;
  BENCH("clock_now_steady", OK(rcl_clock_get_now(&clock, &now)));
  BENCH("clock_now_ros", OK(rcl_clock_get_now(&ros_clock, &now)));
  bool ready;
  BENCH("timer_is_ready", OK(rcl_timer_is_ready(&timers[0], &ready)));
  BENCH("timer_call", OK(rcl_timer_call(&timers[0])));

  rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&set, SUBSCRIPTIONS, 1, TIMERS, 0, 0, 0, &context, allocator));
#define FILL(subs, tims) \
  OK(rcl_wait_set_clear(&set)); \
  for (int i = 0; i < subs; i++) {OK(rcl_wait_set_add_subscription(&set, &subscriptions[i], NULL));} \
  for (int i = 0; i < tims; i++) {OK(rcl_wait_set_add_timer(&set, &timers[i], NULL));} \
  OK(rcl_wait_set_add_guard_condition(&set, &guard, NULL));
  BENCH("wait_set_fill_20subs_20timers", FILL(SUBSCRIPTIONS, TIMERS));
  // rmw_wait がすぐ戻るように、毎回 guard condition を起こしておく。
#define WAIT(subs, tims) \
  FILL(subs, tims); \
  OK(rcl_trigger_guard_condition(&guard)); \
  OK(rcl_wait(&set, 1000000000));
  BENCH("wait_1sub", WAIT(1, 0));
  BENCH("wait_20subs", WAIT(SUBSCRIPTIONS, 0));
  BENCH("wait_20timers", WAIT(0, TIMERS));
  BENCH("wait_20subs_20timers", WAIT(SUBSCRIPTIONS, TIMERS));
  (void)ret;
  BENCH_EXIT();
}
