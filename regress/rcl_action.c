// 上流にある不具合の再現。docs/DEVIATIONS.md の「直したバグ」のうち、外から観測できるものを1つずつ試す。
// 使い方: rcl_action <項目名>   直っていれば "ok"、上流の不具合が出れば "bug: ..." を出す（クラッシュもありうる）。
// libs: -lrcl_action -lrcl -lrmw -lrcutils -ltest_msgs__rosidl_typesupport_c -ltest_msgs__rosidl_generator_c
#include <rcl/error_handling.h>
#include <rcl/rcl.h>
#include <rcl_action/names.h>
#include <rcl_action/rcl_action.h>
#include <test_msgs/action/fibonacci.h>
#include "common.h"

static rcl_context_t context;
static rcl_node_t node;
static rcl_clock_t ros_clock;
static struct counter counter;
static rcl_allocator_t allocator;
static rcl_action_server_t server;

static void start_server(void)
{
  rcl_action_server_options_t options = rcl_action_server_get_default_options();
  options.allocator = allocator;
  server = rcl_action_get_zero_initialized_server();
  OK(rcl_action_server_init(
      &server, &node, &ros_clock, ROSIDL_GET_ACTION_TYPE_SUPPORT(test_msgs, Fibonacci), "action",
      &options));
}

static rcl_action_goal_handle_t * accept(uint8_t id)
{
  rcl_action_goal_info_t info = rcl_action_get_zero_initialized_goal_info();
  info.goal_id.uuid[0] = id;
  return rcl_action_accept_new_goal(&server, &info);
}

static void accept_out_of_memory(void)
{
  start_server();
  for (uint8_t id = 1; id <= 3; id++) {if (!accept(id)) {puts("accept failed"); return;}}
  counter.fail_after = counter.calls + 1;
  if (accept(9)) {puts("accept succeeded"); return;}
  rcl_reset_error();
  counter.fail_after = INT64_MAX;
  rcl_action_goal_handle_t * handle = accept(4);
  rcl_action_goal_status_array_t status = rcl_action_get_zero_initialized_goal_status_array();
  OK(rcl_action_get_goal_status_array(&server, &status));
  puts(handle && status.msg.status_list.size == 4 ? "ok" : "bug: goals lost");
}

static void expire_out_of_memory(void)
{
  start_server();
  rcl_action_goal_handle_t handles[3];
  for (uint8_t id = 0; id < 3; id++) {handles[id] = *accept(id + 1);}
  OK(rcl_action_update_goal_state(&handles[0], GOAL_EVENT_EXECUTE));
  OK(rcl_action_update_goal_state(&handles[0], GOAL_EVENT_SUCCEED));
  OK(rcl_action_notify_goal_done(&server));
  OK(rcl_set_ros_time_override(&ros_clock, RCUTILS_S_TO_NS(10000)));
  rcl_action_goal_info_t expired[3];
  size_t count = 0;
  counter.fail_after = counter.calls;
  if (rcl_action_expire_goals(&server, expired, 3, &count) != RCL_RET_OK) {rcl_reset_error();}
  counter.fail_after = INT64_MAX;
  OK(rcl_action_server_fini(&server, &node));
  puts("ok");
}

static rcl_action_goal_handle_t make_handle(void)
{
  rcl_action_goal_info_t info = rcl_action_get_zero_initialized_goal_info();
  rcl_action_goal_handle_t handle = rcl_action_get_zero_initialized_goal_handle();
  OK(rcl_action_goal_handle_init(&handle, &info, allocator));
  return handle;
}

static void goal_handle_fini_twice(void)
{
  rcl_action_goal_handle_t handle = make_handle();
  OK(rcl_action_goal_handle_fini(&handle));
  if (rcl_action_goal_handle_fini(&handle) != RCL_RET_OK) {rcl_reset_error();}
  puts(counter.live == 0 ? "ok" : "bug: freed twice");
}

static void event_out_of_range(void)
{
  rcl_action_goal_handle_t handle = make_handle();
  rcl_ret_t ret = rcl_action_update_goal_state(&handle, (rcl_action_goal_event_t)0x7fffffff);
  puts(ret == RCL_RET_ACTION_GOAL_EVENT_INVALID ? "ok" : "bug: accepted");
}

static void server_not_in_wait_set(void)
{
  start_server();
  rcl_wait_set_t wait_set = rcl_get_zero_initialized_wait_set();
  OK(rcl_wait_set_init(&wait_set, 0, 1, 0, 0, 0, 0, &context, allocator));
  bool ready[4];
  OK(rcl_action_server_wait_set_get_entities_ready(
      &wait_set, &server, &ready[0], &ready[1], &ready[2], &ready[3]));
  puts(ready[0] || ready[1] || ready[2] || ready[3] ? "bug: reported ready" : "ok");
}

static void callback_on_zero_server(void)
{
  rcl_action_server_t zero = rcl_action_get_zero_initialized_server();
  rcl_ret_t ret = rcl_action_server_set_expired_event_callback(&zero, NULL, NULL);
  puts(ret == RCL_RET_ACTION_SERVER_INVALID ? "ok" : "bug: accepted");
}

static void long_action_name(void)
{
  static char name[3000];
  memset(name, 'x', sizeof(name) - 1);
  char * goal = NULL, * result = NULL;
  OK(rcl_action_get_goal_service_name(name, allocator, &goal));
  OK(rcl_action_get_result_service_name(name, allocator, &result));
  puts(strcmp(goal, result) ? "ok" : "bug: goal and result services share one name");
}

static const case_t CASES[] = {
  {"accept_out_of_memory", accept_out_of_memory},
  {"expire_out_of_memory", expire_out_of_memory},
  {"goal_handle_fini_twice", goal_handle_fini_twice},
  {"event_out_of_range", event_out_of_range},
  {"server_not_in_wait_set", server_not_in_wait_set},
  {"callback_on_zero_server", callback_on_zero_server},
  {"long_action_name", long_action_name},
};

int main(int argc, char ** argv)
{
  allocator = counting(&counter);
  if (argc > 1) {
    rcl_allocator_t standard = rcl_get_default_allocator();
    rcl_init_options_t options = rcl_get_zero_initialized_init_options();
    OK(rcl_init_options_init(&options, standard));
    context = rcl_get_zero_initialized_context();
    OK(rcl_init(0, NULL, &options, &context));
    node = rcl_get_zero_initialized_node();
    rcl_node_options_t node_options = rcl_node_get_default_options();
    OK(rcl_node_init(&node, "node", "", &context, &node_options));
    OK(rcl_ros_clock_init(&ros_clock, &standard));
    OK(rcl_enable_ros_time_override(&ros_clock));
  }
  RUN_CASE(CASES, argv[1]);
  fflush(stdout);
  return 0;
}
