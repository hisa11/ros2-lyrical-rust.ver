// librcl_action のゴール管理。rmw はどちらの版でも同じ公式の .so を使う。
// libs: -lrcl_action -lrcl -lrcutils -lrmw -ltest_msgs__rosidl_typesupport_c -ltest_msgs__rosidl_generator_c
#include <rcl/error_handling.h>
#include <rcl/rcl.h>
#include <rcl_action/rcl_action.h>
#include <test_msgs/action/fibonacci.h>
#include "common.h"

#define OK(call) \
  do { \
    if ((call) != RCL_RET_OK) { \
      fprintf(stderr, "%s: %s\n", #call, rcl_get_error_string().str); \
      exit(1); \
    } \
  } while (0)

enum {GOALS = 1000};
static rcl_node_t node;
static rcl_clock_t ros_clock;
static rcl_action_goal_handle_t handles[GOALS];

static rcl_action_goal_info_t goal(uint64_t i)
{
  rcl_action_goal_info_t info = rcl_action_get_zero_initialized_goal_info();
  uint64_t id[2] = {(i + 1) * 0x9E3779B97F4A7C15ull, (i + 1) * 0xBF58476D1CE4E5B9ull};
  memcpy(info.goal_id.uuid, id, sizeof(id));
  return info;
}

static rcl_action_server_t start(int goals)
{
  rcl_action_server_options_t options = rcl_action_server_get_default_options();
  rcl_action_server_t server = rcl_action_get_zero_initialized_server();
  OK(rcl_action_server_init(
      &server, &node, &ros_clock, ROSIDL_GET_ACTION_TYPE_SUPPORT(test_msgs, Fibonacci), "bench", &options));
  for (int i = 0; i < goals; i++) {
    rcl_action_goal_info_t info = goal(i);
    handles[i] = *rcl_action_accept_new_goal(&server, &info);
  }
  return server;
}

static void finish(rcl_action_server_t * server, int goals)
{
  for (int i = 0; i < goals; i++) {OK(rcl_action_goal_handle_fini(&handles[i]));}
  OK(rcl_action_server_fini(server, &node));
}

int main(void)
{
  rcl_allocator_t allocator = rcl_get_default_allocator();
  rcl_init_options_t init_options = rcl_get_zero_initialized_init_options();
  OK(rcl_init_options_init(&init_options, allocator));
  rcl_context_t context = rcl_get_zero_initialized_context();
  OK(rcl_init(0, NULL, &init_options, &context));
  node = rcl_get_zero_initialized_node();
  rcl_node_options_t node_options = rcl_node_get_default_options();
  OK(rcl_node_init(&node, "bench", "", &context, &node_options));
  OK(rcl_ros_clock_init(&ros_clock, &allocator));
  OK(rcl_enable_ros_time_override(&ros_clock));
  OK(rcl_set_ros_time_override(&ros_clock, RCUTILS_S_TO_NS(1000)));

  rcl_action_goal_info_t missing = goal(GOALS + 5);
  const int sizes[] = {10, GOALS};
  for (int k = 0; k < 2; k++) {
    char name[64];
#define NAME(text) (snprintf(name, sizeof(name), "%s_%dgoals", text, sizes[k]), name)
    rcl_action_server_t server = start(sizes[k]);
    BENCH(NAME("goal_exists"), if (rcl_action_server_goal_exists(&server, &missing)) {exit(1);});
    BENCH(NAME("status_array"), {
      rcl_action_goal_status_array_t status = rcl_action_get_zero_initialized_goal_status_array();
      OK(rcl_action_get_goal_status_array(&server, &status));
      OK(rcl_action_goal_status_array_fini(&status));
    });
    BENCH(NAME("cancel_all"), {
      rcl_action_cancel_request_t request = rcl_action_get_zero_initialized_cancel_request();
      rcl_action_cancel_response_t response = rcl_action_get_zero_initialized_cancel_response();
      OK(rcl_action_process_cancel_request(&server, &request, &response));
      OK(rcl_action_cancel_response_fini(&response));
    });
    finish(&server, sizes[k]);
    BENCH(NAME("accept_and_expire"), {
      OK(rcl_set_ros_time_override(&ros_clock, RCUTILS_S_TO_NS(1000)));
      rcl_action_server_t busy = start(sizes[k]);
      for (int i = 0; i < sizes[k]; i++) {
        OK(rcl_action_update_goal_state(&handles[i], GOAL_EVENT_EXECUTE));
        OK(rcl_action_update_goal_state(&handles[i], GOAL_EVENT_SUCCEED));
      }
      OK(rcl_action_notify_goal_done(&busy));
      OK(rcl_set_ros_time_override(&ros_clock, RCUTILS_S_TO_NS(100000)));
      OK(rcl_action_expire_goals(&busy, NULL, 0, NULL));
      finish(&busy, sizes[k]);
    });
  }

  rcl_action_server_t server = start(1);
  rcl_action_client_t client = rcl_action_get_zero_initialized_client();
  rcl_action_client_options_t client_options = rcl_action_client_get_default_options();
  OK(rcl_action_client_init(
      &client, &node, ROSIDL_GET_ACTION_TYPE_SUPPORT(test_msgs, Fibonacci), "bench", &client_options));
  rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&set, 2, 0, 1, 3, 3, 0, &context, allocator));
  bool ready[4];
  BENCH("wait_set_fill_server", {
    OK(rcl_wait_set_clear(&set));
    OK(rcl_action_wait_set_add_action_server(&set, &server, NULL));
  });
  BENCH("server_entities_ready", OK(rcl_action_server_wait_set_get_entities_ready(
      &set, &server, &ready[0], &ready[1], &ready[2], &ready[3])));
  test_msgs__action__Fibonacci_FeedbackMessage feedback;
  test_msgs__action__Fibonacci_FeedbackMessage__init(&feedback);
  BENCH("take_feedback_empty", if (rcl_action_take_feedback(&client, &feedback) == RCL_RET_OK) {exit(1);});
  BENCH_EXIT();
}
