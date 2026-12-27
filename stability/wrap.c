// rcl_wait の通し番号（32bit）が一周する前後で、正しく待てて、二重登録も見つかるか。
//   wrap <librcl.so の中の番号の位置>     tools/dev.sh exec stability/wrap.sh が nm で調べて渡す
// 毎秒1000回待つと約50日で一周する。実際に43億回待つ代わりに、番号を直接書き換えて一周の直前にする。
// libs: -lrcl -lrmw -lrcutils -lrosidl_runtime_c
#define _GNU_SOURCE
#include <dlfcn.h>
#include <link.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "rcl/rcl.h"
#include "rcutils/error_handling.h"

#define CHECK(expression) \
  do { if ((expression) != RCL_RET_OK) { \
      printf("NG %s:%d %s\n", __FILE__, __LINE__, rcutils_get_error_string().str); return 1;} } while (0)

int main(int argc, char ** argv)
{
  Dl_info info;
  if (argc < 2 || !dladdr((void *)rcl_init, &info)) {return 2;}
  _Atomic uint32_t * waits = (_Atomic uint32_t *)((char *)info.dli_fbase + strtoul(argv[1], NULL, 16));

  rcl_allocator_t allocator = rcl_get_default_allocator();
  rcl_init_options_t options = rcl_get_zero_initialized_init_options();
  CHECK(rcl_init_options_init(&options, allocator));
  rcl_context_t context = rcl_get_zero_initialized_context();
  CHECK(rcl_init(0, NULL, &options, &context));

  uint32_t before = *waits;
  int wrong = 0, missed = 0;
  for (int round = 0; round < 3; ++round) {
    *waits = UINT32_MAX - 3;
    for (int i = 0; i < 8; ++i) {
      // 作ったばかり（番号0のまま）のものと、前の一周で同じ番号を付けられたものの両方が入る。
      static rcl_guard_condition_t old[2];
      static bool created;
      rcl_guard_condition_t fresh = rcl_get_zero_initialized_guard_condition();
      CHECK(rcl_guard_condition_init(&fresh, &context, rcl_guard_condition_get_default_options()));
      if (!created) {
        for (int k = 0; k < 2; ++k) {
          old[k] = rcl_get_zero_initialized_guard_condition();
          CHECK(rcl_guard_condition_init(&old[k], &context, rcl_guard_condition_get_default_options()));
        }
        created = true;
      }
      for (int duplicate = 0; duplicate < 2; ++duplicate) {
        rcl_wait_set_t set = rcl_get_zero_initialized_wait_set();
        CHECK(rcl_wait_set_init(&set, 0, 4, 0, 0, 0, 0, &context, allocator));
        CHECK(rcl_wait_set_add_guard_condition(&set, &old[0], NULL));
        CHECK(rcl_wait_set_add_guard_condition(&set, &fresh, NULL));
        CHECK(rcl_wait_set_add_guard_condition(&set, &old[1], NULL));
        if (duplicate) {CHECK(rcl_wait_set_add_guard_condition(&set, &fresh, NULL));}
        CHECK(rcl_trigger_guard_condition(&fresh));
        rcl_ret_t ret = rcl_wait(&set, RCL_MS_TO_NS(100));
        if (!duplicate) {wrong += ret != RCL_RET_OK || set.guard_conditions[1] == NULL;}
        if (duplicate) {missed += ret != RCL_RET_WAIT_SET_INVALID;}
        rcutils_reset_error();
        CHECK(rcl_wait_set_fini(&set));
      }
      CHECK(rcl_guard_condition_fini(&fresh));
    }
  }
  printf("番号 %u から、%u → 0 → %u と一周を3回: 誤って断った・起きなかった %d、二重登録の見逃し %d\n",
    before, UINT32_MAX - 3, *waits, wrong, missed);
  CHECK(rcl_shutdown(&context));
  return *waits > 1000 || wrong || missed;
}
