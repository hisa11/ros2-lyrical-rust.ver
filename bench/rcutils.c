// librcutils のログ・文字列・ハッシュ表。
// libs: -lrcutils
#include <rcutils/allocator.h>
#include <rcutils/error_handling.h>
#include <rcutils/format_string.h>
#include <rcutils/logging.h>
#include <rcutils/logging_macros.h>
#include <rcutils/repl_str.h>
#include <rcutils/split.h>
#include <rcutils/strdup.h>
#include <rcutils/time.h>
#include <rcutils/types/hash_map.h>
#include <rcutils/types/string_map.h>
#include "common.h"

int main(void)
{
  // ログの書き出し先は /dev/null。端末の速さではなく書式化の速さを測る。
  if (!freopen("/dev/null", "w", stderr)) {return 1;}
  rcutils_allocator_t allocator = rcutils_get_default_allocator();
  if (rcutils_logging_initialize() != RCUTILS_RET_OK) {return 1;}

  BENCH("log_disabled_debug", RCUTILS_LOG_DEBUG_NAMED("rclcpp", "value %d", 1));
  BENCH("log_disabled_nested_name", RCUTILS_LOG_DEBUG_NAMED("a.b.c.d.e", "value %d", 1));
  if (rcutils_logging_set_logger_level("some.logger", RCUTILS_LOG_SEVERITY_WARN) != 0) {return 1;}
  BENCH("log_disabled_with_level_set", RCUTILS_LOG_INFO_NAMED("some.logger.child", "value %d", 1));
  BENCH("log_info_formatted", RCUTILS_LOG_INFO_NAMED("rclcpp", "value %d %s", 1, "text"));

  BENCH("set_and_reset_error", RCUTILS_SET_ERROR_MSG("something failed"); rcutils_reset_error());
  BENCH("format_string", free(rcutils_format_string(allocator, "%s/%s", "/namespace", "topic")));
  BENCH("strdup", free(rcutils_strdup("/namespace/topic", allocator)));
  BENCH("repl_str", free(rcutils_repl_str("/a/b/c/d/e", "/", "__", &allocator)));
  rcutils_string_array_t parts;
  BENCH("split",
    if (rcutils_split("/a/b/c/d/e", '/', allocator, &parts) != 0) {abort();}
    if (rcutils_string_array_fini(&parts) != 0) {abort();});
  rcutils_time_point_value_t now;
  BENCH("steady_time_now", if (rcutils_steady_time_now(&now) != 0) {abort();});

  char keys[200][32];
  rcutils_hash_map_t map = rcutils_get_zero_initialized_hash_map();
  for (int i = 0; i < 200; i++) {snprintf(keys[i], sizeof(keys[i]), "logger.name.%d", i);}
#define INIT() \
  if (rcutils_hash_map_init( \
      &map, 2, sizeof(char *), sizeof(int), rcutils_hash_map_string_hash_func, \
      rcutils_hash_map_string_cmp_func, &allocator) != 0) {abort();}
  BENCH("hash_map_build_200",
    INIT();
    for (int k = 0; k < 200; k++) {
      const char * key = keys[k];
      if (rcutils_hash_map_set(&map, &key, &k) != 0) {abort();}
    }
    if (rcutils_hash_map_fini(&map) != 0) {abort();});
  INIT();
  for (int k = 0; k < 200; k++) {
    const char * key = keys[k];
    if (rcutils_hash_map_set(&map, &key, &k) != 0) {abort();}
  }
  int value;
  const char * key = keys[137];
  BENCH("hash_map_get", if (rcutils_hash_map_get(&map, &key, &value) != 0) {abort();});
  rcutils_string_map_t strings = rcutils_get_zero_initialized_string_map();
  if (rcutils_string_map_init(&strings, 0, allocator) != 0) {return 1;}
  for (int k = 0; k < 10; k++) {if (rcutils_string_map_set(&strings, keys[k], "v") != 0) {abort();}}
  BENCH("string_map_get_10", if (!rcutils_string_map_get(&strings, keys[7])) {abort();});
  return 0;
}
