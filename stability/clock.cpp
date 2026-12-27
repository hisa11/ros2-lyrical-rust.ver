// 時刻が飛んでも、タイマー・待ち・時計の3種が上流と同じように動き続けるか。
//   clock jump|sim|uptime      tools/dev.sh exec stability/clock.sh が C版とRust版で動かす
// libs: -lrclcpp -lrcl -lrmw -lrcutils -lrosidl_runtime_c -ltracetools -llibstatistics_collector -lrosgraph_msgs__rosidl_typesupport_cpp -lrcl_interfaces__rosidl_typesupport_cpp -lstatistics_msgs__rosidl_typesupport_cpp
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>

#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <string>
#include <thread>

#include "rclcpp/rclcpp.hpp"
#include "rosgraph_msgs/msg/clock.hpp"

using namespace std::chrono_literals;

static std::atomic<int64_t> * realtime_offset;

static void open_offset()
{
  int file = open(std::getenv("CLOCK_FILE"), O_RDWR);
  realtime_offset = static_cast<std::atomic<int64_t> *>(
    mmap(nullptr, sizeof(int64_t), PROT_READ | PROT_WRITE, MAP_SHARED, file, 0));
}

struct Counts
{
  std::atomic<int> steady{0}, system{0}, ros{0};
  std::string take()
  {
    return "steady " + std::to_string(steady.exchange(0)) + " system " + std::to_string(system.exchange(0)) +
           " ros " + std::to_string(ros.exchange(0));
  }
};

// 10ms 周期のタイマーを3種の時計で動かし、時刻を飛ばしながら1秒ごとの回数を数える。
static int jump()
{
  open_offset();
  auto node = std::make_shared<rclcpp::Node>("jump");
  Counts counts;
  auto system_clock = std::make_shared<rclcpp::Clock>(RCL_SYSTEM_TIME);
  auto t1 = node->create_wall_timer(10ms, [&] {++counts.steady;});
  auto t2 = rclcpp::create_timer(node, system_clock, 10ms, [&] {++counts.system;});
  auto t3 = rclcpp::create_timer(node, node->get_clock(), 10ms, [&] {++counts.ros;});
  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(node);
  std::thread spinner([&] {executor.spin();});
  std::this_thread::sleep_for(500ms);
  struct {const char * what; int64_t to;} steps[] = {
    {"そのまま", 0}, {"1時間進む", 3600}, {"1時間戻る", 0}, {"10年進む（RTC電池切れからの同期）", 315360000},
    {"1970年に戻る", -1798000000}, {"元に戻る", 0}};
  for (auto & step : steps) {
    realtime_offset->store(step.to * 1000000000);
    counts.take();
    std::this_thread::sleep_for(1s);
    std::printf("  %-44s %s\n", step.what, counts.take().c_str());
    std::fflush(stdout);
  }
  RCLCPP_INFO(node->get_logger(), "still logging");
  executor.cancel();
  spinner.join();
  return 0;
}

// use_sim_time。rosbag2 のループ再生のように /clock が戻る、止まる、大きく進む。
static int sim()
{
  auto node = std::make_shared<rclcpp::Node>(
    "sim", rclcpp::NodeOptions().parameter_overrides({{"use_sim_time", true}}));
  auto source = std::make_shared<rclcpp::Node>("source");
  auto publisher = source->create_publisher<rosgraph_msgs::msg::Clock>("/clock", rclcpp::ClockQoS());
  Counts counts;
  std::atomic<int> before{0}, after{0};
  auto handler = node->get_clock()->create_jump_callback(
    [&] {++before;}, [&](const rcl_time_jump_t &) {++after;}, [] {
      rcl_jump_threshold_t threshold;
      threshold.on_clock_change = true;
      threshold.min_forward.nanoseconds = 1000000000;
      threshold.min_backward.nanoseconds = -1;
      return threshold;
    }());
  auto t1 = node->create_wall_timer(10ms, [&] {++counts.steady;});
  auto t3 = rclcpp::create_timer(node, node->get_clock(), 10ms, [&] {++counts.ros;});
  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(node);
  std::thread spinner([&] {executor.spin();});
  std::this_thread::sleep_for(500ms);
  auto play = [&](const char * what, int64_t from_ms, int64_t step_ms) {
      counts.take();
      before = after = 0;
      for (int i = 0; i < 200; ++i) {
        rosgraph_msgs::msg::Clock message;
        message.clock = rclcpp::Time((from_ms + i * step_ms) * 1000000);
        publisher->publish(message);
        std::this_thread::sleep_for(5ms);
      }
      std::printf("  %-44s %s 飛びの通知 %d/%d\n", what, counts.take().c_str(), before.load(), after.load());
      std::fflush(stdout);
    };
  play("1倍速", 100000, 5);
  play("停止", 101000, 0);
  play("ループして先頭へ戻る", 100000, 5);
  play("1000秒先へ飛ぶ", 1100000, 5);
  play("0へ戻る", 1, 5);
  play("20倍速", 2000000, 100);
  executor.cancel();
  spinner.join();
  return 0;
}

// 起動してから長くたったPCと同じ単調時刻で、普通に動くか（呼ぶ側が time namespace で単調時刻を進めておく）。
static int uptime()
{
  auto node = std::make_shared<rclcpp::Node>("uptime");
  Counts counts;
  auto t1 = node->create_wall_timer(10ms, [&] {++counts.steady;});
  auto t3 = rclcpp::create_timer(node, node->get_clock(), 10ms, [&] {++counts.ros;});
  auto publisher = node->create_publisher<rosgraph_msgs::msg::Clock>("tick", 10);
  std::atomic<int> received{0};
  auto subscription = node->create_subscription<rosgraph_msgs::msg::Clock>(
    "tick", 10, [&](rosgraph_msgs::msg::Clock::ConstSharedPtr) {++received;});
  auto t4 = node->create_wall_timer(10ms, [&] {publisher->publish(rosgraph_msgs::msg::Clock());});
  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(node);
  std::thread spinner([&] {executor.spin();});
  std::this_thread::sleep_for(1s);
  counts.take();
  received = 0;
  std::this_thread::sleep_for(2s);
  auto now = std::chrono::steady_clock::now().time_since_epoch();
  std::printf("  起動から %.0f 日  2秒間に steady %d ros %d 受信 %d\n",
    std::chrono::duration<double>(now).count() / 86400, counts.steady.load(), counts.ros.load(), received.load());
  executor.cancel();
  spinner.join();
  return 0;
}

int main(int argc, char ** argv)
{
  rclcpp::init(argc, argv);
  std::string mode = argc > 1 ? argv[1] : "";
  int ret = mode == "jump" ? jump() : mode == "sim" ? sim() : mode == "uptime" ? uptime() : 2;
  rclcpp::shutdown();
  return ret;
}
