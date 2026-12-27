// RMW（C++）や spdlog の例外が、コア層の関数を通り抜けたあとも使い続けられるか。
//   tools/dev.sh exec stability/exception.sh
//
// メモリ不足のとき rmw_publish は std::bad_alloc を投げる。例外はコア層を通って rclcpp まで届き、
// rclcpp が受け止めて動き続ける。コア層がロックや「使用中」の印を残すと、後で止まるか落ちる。
// libs: -rdynamic -lrclcpp -lrcl -lrmw -lrcutils -lrosidl_runtime_c -ltracetools -llibstatistics_collector -lrcl_logging_interface -lstd_msgs__rosidl_typesupport_cpp -lrcl_interfaces__rosidl_typesupport_cpp -lstatistics_msgs__rosidl_typesupport_cpp -ldl

#include <dlfcn.h>
#include <unistd.h>

#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <future>
#include <memory>
#include <new>
#include <string>
#include <thread>

#include "rcl/logging_rosout.h"
#include "rcl/rcl.h"
#include "rclcpp/rclcpp.hpp"
#include "rcl_logging_interface/rcl_logging_interface.h"
#include "rmw/rmw.h"
#include "std_msgs/msg/string.hpp"

static std::atomic<bool> throw_in_publish{false};
static std::atomic<bool> throw_in_external_log{false};
static std::atomic<bool> throw_in_destroy{false};
static std::atomic<int> thrown{0};

// 実行ファイルの定義が、共有ライブラリのものより先に使われる。
extern "C" rmw_ret_t rmw_publish(
  const rmw_publisher_t * publisher, const void * message, rmw_publisher_allocation_t * allocation)
{
  static auto original = reinterpret_cast<decltype(&rmw_publish)>(dlsym(RTLD_NEXT, "rmw_publish"));
  if (throw_in_publish) {
    ++thrown;
    throw std::bad_alloc();
  }
  return original(publisher, message, allocation);
}

extern "C" void rcl_logging_external_log(int severity, const char * name, const char * message)
{
  static auto original = reinterpret_cast<decltype(&rcl_logging_external_log)>(
    dlsym(RTLD_NEXT, "rcl_logging_external_log"));
  if (throw_in_external_log) {
    ++thrown;
    throw std::bad_alloc();
  }
  original(severity, name, message);
}

extern "C" rmw_ret_t rmw_destroy_publisher(rmw_node_t * node, rmw_publisher_t * publisher)
{
  static auto original =
    reinterpret_cast<decltype(&rmw_destroy_publisher)>(dlsym(RTLD_NEXT, "rmw_destroy_publisher"));
  if (throw_in_destroy.exchange(false)) {
    ++thrown;
    throw std::bad_alloc();
  }
  return original(node, publisher);
}

static int failures = 0;

enum class On {this_thread, another_thread};

// `work` が3秒で戻らなければ、止まったとみなして終わる。
static void step(const char * what, On where, std::function<bool()> work)
{
  std::promise<void> finished;
  std::thread watchdog([&, result = finished.get_future()] {
      if (result.wait_for(std::chrono::seconds(3)) != std::future_status::ready) {
        printf("%s: 戻らない\n", what);
        fflush(stdout);
        _exit(2);
      }
    });
  bool ok = where == On::this_thread ? work() : std::async(std::launch::async, work).get();
  finished.set_value();
  watchdog.join();
  failures += !ok;
  printf("%s: %s\n", what, ok ? "ok" : "NG");
  fflush(stdout);
}

static bool logs_throw(const rclcpp::Node::SharedPtr & node, int count)
{
  int before = thrown;
  for (int i = 0; i < count; ++i) {
    RCLCPP_INFO(node->get_logger(), "log %d", i);
  }
  return thrown - before == count;
}

static long allocations_left = -1;  // 負の間は失敗しない

static void * throwing_allocate(size_t size, void *)
{
  if (allocations_left >= 0 && allocations_left-- == 0) {++thrown; throw std::bad_alloc();}
  return std::malloc(size);
}
static void * throwing_zero_allocate(size_t count, size_t size, void * state)
{
  void * pointer = throwing_allocate(count * size, state);
  return pointer ? std::memset(pointer, 0, count * size) : pointer;
}
static void * throwing_reallocate(void * pointer, size_t size, void *)
{
  if (allocations_left >= 0 && allocations_left-- == 0) {++thrown; throw std::bad_alloc();}
  return std::realloc(pointer, size);
}
static void release(void * pointer, void *) {std::free(pointer);}

// 子ロガーの追加の途中で、確保する関数が例外を投げる。表に、解放済みの名前が残らないこと。
static bool sublogger_allocations_throw()
{
  rcl_allocator_t allocator = {throwing_allocate, release, throwing_reallocate, throwing_zero_allocate, nullptr};
  rcl_init_options_t init_options = rcl_get_zero_initialized_init_options();
  rcl_context_t context = rcl_get_zero_initialized_context();
  rcl_node_t node = rcl_get_zero_initialized_node();
  rcl_node_options_t node_options = rcl_node_get_default_options();
  bool ok = rcl_init_options_init(&init_options, rcl_get_default_allocator()) == RCL_RET_OK &&
    rcl_init(0, nullptr, &init_options, &context) == RCL_RET_OK &&
    rcl_logging_rosout_init(&allocator) == RCL_RET_OK &&
    rcl_node_init(&node, "parent", "", &context, &node_options) == RCL_RET_OK &&
    rcl_logging_rosout_init_publisher_for_node(&node) == RCL_RET_OK;
  bool finished = false;
  for (int round = 0; ok && !finished; ++round) {
    // 表が大きくなる途中の失敗も通るように、名前を毎回変える
    for (int name = 0; name < 40; ++name) {
      std::string child = "child" + std::to_string(round) + "_" + std::to_string(name);
      allocations_left = round;
      try {
        finished = rcl_logging_rosout_add_sublogger("parent", child.c_str()) == RCL_RET_OK && allocations_left >= 0;
      } catch (const std::bad_alloc &) {
        finished = false;
      }
      allocations_left = -1;
      rcl_reset_error();
    }
  }
  ok = ok && rcl_logging_rosout_fini_publisher_for_node(&node) == RCL_RET_OK &&
    rcl_node_fini(&node) == RCL_RET_OK && rcl_logging_rosout_fini() == RCL_RET_OK &&
    rcl_shutdown(&context) == RCL_RET_OK && rcl_context_fini(&context) == RCL_RET_OK &&
    rcl_init_options_fini(&init_options) == RCL_RET_OK;
  return ok;
}

// /rosout のパブリッシャを表に加える途中で、確保する関数が例外を投げる。呼び出し側はノードを捨てる（rclcpp と同じ）ので、
// 表に、捨てられたノードが残らないこと。
static bool publisher_allocations_throw()
{
  rcl_allocator_t allocator = {throwing_allocate, release, throwing_reallocate, throwing_zero_allocate, nullptr};
  rcl_init_options_t init_options = rcl_get_zero_initialized_init_options();
  rcl_context_t context = rcl_get_zero_initialized_context();
  rcl_node_options_t node_options = rcl_node_get_default_options();
  if (rcl_init_options_init(&init_options, rcl_get_default_allocator()) != RCL_RET_OK ||
    rcl_init(0, nullptr, &init_options, &context) != RCL_RET_OK || rcl_logging_rosout_init(&allocator) != RCL_RET_OK)
  {
    return false;
  }
  for (int number = 0; number < 24; ++number) {
    auto node = std::make_unique<rcl_node_t>(rcl_get_zero_initialized_node());
    std::string name = "node" + std::to_string(number);
    if (rcl_node_init(node.get(), name.c_str(), "", &context, &node_options) != RCL_RET_OK) {return false;}
    allocations_left = number % 2;  // 0なら項目の確保、1なら項目を入れたあとに表を伸ばす確保
    bool threw = false;
    try {
      if (rcl_logging_rosout_init_publisher_for_node(node.get()) != RCL_RET_OK) {return false;}
    } catch (const std::bad_alloc &) {
      threw = true;
    }
    allocations_left = -1;
    if (threw) {
      std::memset(node.get(), 0xA5, sizeof(rcl_node_t));
    } else {
      node.release();  // 動いているノード
    }
  }
  return thrown > 12 && rcl_logging_rosout_fini() == RCL_RET_OK;
}

int main(int argc, char ** argv)
{
  if (argc > 1 && std::string(argv[1]) == "sublogger") {
    step("子ロガーの追加中に、確保が例外を投げる", On::this_thread, sublogger_allocations_throw);
    return failures != 0;
  }
  if (argc > 1 && std::string(argv[1]) == "publisher") {
    step("/rosout のパブリッシャの登録中に、確保が例外を投げる", On::this_thread, publisher_allocations_throw);
    return failures != 0;
  }
  rclcpp::init(argc, argv);
  auto node = std::make_shared<rclcpp::Node>("thrower");
  auto other = std::make_shared<rclcpp::Node>("other");
  auto publisher = node->create_publisher<std_msgs::msg::String>("chatter", 10);

  throw_in_publish = true;
  step("送信の例外が呼び出し側まで届く（1000回）", On::this_thread, [&] {
      int caught = 0;
      for (int i = 0; i < 1000; ++i) {
        try {
          publisher->publish(std_msgs::msg::String());
        } catch (const std::bad_alloc &) {
          ++caught;
        }
      }
      return caught == 1000;
    });
  step("ログ（/rosout）の途中の例外 1000回", On::this_thread, [&] {return logs_throw(node, 1000);});
  throw_in_publish = false;
  step("そのあとの送信とログ", On::this_thread, [&] {
      publisher->publish(std_msgs::msg::String());
      RCLCPP_INFO(node->get_logger(), "again");
      return true;
    });
  step("そのノードを別のスレッドで破棄", On::another_thread, [&] {publisher.reset(); node.reset(); return true;});
  step("同じ名前のノードを作り直してログ", On::this_thread, [&] {
      node = std::make_shared<rclcpp::Node>("thrower");
      RCLCPP_INFO(node->get_logger(), "recreated");
      return true;
    });
  throw_in_external_log = true;
  step("ログファイルへの出力の途中の例外 1000回", On::this_thread, [&] {return logs_throw(node, 1000);});
  throw_in_external_log = false;
  step("他のノードのログ", On::this_thread, [&] {RCLCPP_INFO(other->get_logger(), "alive"); return true;});
  throw_in_destroy = true;
  step("終了（別のスレッド）の途中で、/rosout の破棄が例外を投げる", On::another_thread, [&] {
      try {rclcpp::shutdown();} catch (const std::bad_alloc &) {}
      return !throw_in_destroy;
    });
  step("そのあとのノードの破棄", On::this_thread, [&] {node.reset(); other.reset(); return true;});
  return failures != 0;
}
