// rcl と RMW の入口で時間を足し合わせる。transport.cpp の layers モードが読む。
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdatomic.h>
#include <stdint.h>
#include <time.h>

#include "rcl/rcl.h"
#include "rmw/rmw.h"

// 0: rcl の中（RMW を含む）、1: RMW の中
int64_t layer_time[2];
int64_t layer_calls[2];

static inline int64_t now(void)
{
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000000000LL + t.tv_nsec;
}

#define LAYER(layer, type, name, parameters, arguments) \
  type name parameters \
  { \
    static type (* original) parameters; \
    if (!original) {original = dlsym(RTLD_NEXT, #name);} \
    int64_t start = now(); \
    type result = original arguments; \
    layer_time[layer] += now() - start; \
    ++layer_calls[layer]; \
    return result; \
  }

LAYER(0, rcl_ret_t, rcl_publish,
  (const rcl_publisher_t * p, const void * m, rmw_publisher_allocation_t * a), (p, m, a))
LAYER(0, rcl_ret_t, rcl_wait, (rcl_wait_set_t * w, int64_t t), (w, t))
LAYER(0, rcl_ret_t, rcl_take,
  (const rcl_subscription_t * s, void * m, rmw_message_info_t * i, rmw_subscription_allocation_t * a), (s, m, i, a))
LAYER(0, rcl_ret_t, rcl_wait_set_clear, (rcl_wait_set_t * w), (w))
LAYER(0, rcl_ret_t, rcl_wait_set_add_subscription,
  (rcl_wait_set_t * w, const rcl_subscription_t * s, size_t * i), (w, s, i))
LAYER(0, rcl_ret_t, rcl_wait_set_add_guard_condition,
  (rcl_wait_set_t * w, const rcl_guard_condition_t * g, size_t * i), (w, g, i))
LAYER(1, rmw_ret_t, rmw_publish,
  (const rmw_publisher_t * p, const void * m, rmw_publisher_allocation_t * a), (p, m, a))
LAYER(1, rmw_ret_t, rmw_wait,
  (rmw_subscriptions_t * s, rmw_guard_conditions_t * g, rmw_services_t * v, rmw_clients_t * c, rmw_events_t * e,
  rmw_wait_set_t * w, const rmw_time_t * t), (s, g, v, c, e, w, t))
LAYER(1, rmw_ret_t, rmw_take_with_info,
  (const rmw_subscription_t * s, void * m, bool * k, rmw_message_info_t * i, rmw_subscription_allocation_t * a),
  (s, m, k, i, a))
