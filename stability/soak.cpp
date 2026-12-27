// 小さなロボットを模した2プロセス。使い続けたときに、メモリ・fd・スレッドが増えないか、処理が抜けないかを見る。
//   soak robot <秒>   1kHz の制御ループ、100Hz のログ、サービス、アクション、パラメータ、ノードの生成と破棄
//   soak peer <秒>    受けた指令を送り返す相手。サービスとアクションのサーバも持つ
// 環境変数 RATE（制御ループの周波数）と CHURN（1秒に作って壊すノードの数）で負荷を変える。
// libs: -lrclcpp -lrclcpp_action -lrclcpp_lifecycle -lrcl_action -lrcl_lifecycle -llibstatistics_collector -ltracetools -lrcl -lrmw -lrcutils -lrosidl_runtime_c -lrcl_interfaces__rosidl_typesupport_cpp -lsensor_msgs__rosidl_typesupport_cpp -lexample_interfaces__rosidl_typesupport_cpp -lstatistics_msgs__rosidl_typesupport_cpp -llifecycle_msgs__rosidl_typesupport_cpp -laction_msgs__rosidl_typesupport_cpp
#include <dirent.h>
#include <malloc.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>
#include <thread>
#include <vector>

#include <example_interfaces/action/fibonacci.hpp>
#include <example_interfaces/srv/add_two_ints.hpp>
#include <rclcpp/rclcpp.hpp>
#include <rclcpp_action/rclcpp_action.hpp>
#include <rclcpp_lifecycle/lifecycle_node.hpp>
#include <sensor_msgs/msg/joint_state.hpp>

using namespace std::chrono_literals;
using Clock = std::chrono::steady_clock;
using AddTwoInts = example_interfaces::srv::AddTwoInts;
using Fibonacci = example_interfaces::action::Fibonacci;
using JointState = sensor_msgs::msg::JointState;

static double environment(const char * name, double fallback)
{
  const char * value = std::getenv(name);
  return value ? std::atof(value) : fallback;
}

static int64_t now_ns()
{
  return std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now().time_since_epoch()).count();
}

static long entries(const char * directory)
{
  long count = -2;  // "." と ".."
  if (DIR * d = opendir(directory)) {
    while (readdir(d)) {count++;}
    closedir(d);
  }
  return count;
}

static long rss_kb()
{
  long size = 0, resident = 0;
  if (FILE * f = std::fopen("/proc/self/statm", "r")) {
    if (std::fscanf(f, "%ld %ld", &size, &resident) != 2) {resident = 0;}
    std::fclose(f);
  }
  return resident * (sysconf(_SC_PAGESIZE) / 1024);
}

// 前回の報告からの最大値
// 例外を数えて続ける。落ちるか続くかではなく、外乱が去ったあとに元へ戻るかを見たいとき
static std::atomic<unsigned long> errors{0};
template<typename F>
static void guarded(F && action)
{
  try {
    action();
  } catch (const std::exception & e) {
    if (errors++ % 100 == 0) {std::fprintf(stderr, "caught: %s\n", e.what());}
  }
}

struct Worst
{
  std::atomic<int64_t> value{0};
  void add(int64_t sample)
  {
    int64_t current = value.load();
    while (sample > current && !value.compare_exchange_weak(current, sample)) {}
  }
  double take_us() {return value.exchange(0) / 1e3;}
};

static void run_peer(double seconds)
{
  auto node = std::make_shared<rclcpp::Node>("peer");
  auto state = node->create_publisher<JointState>("state", 10);
  auto command = node->create_subscription<JointState>(
    "command", 10, [state](JointState::ConstSharedPtr message) {state->publish(*message);});
  auto add = node->create_service<AddTwoInts>(
    "add", [](AddTwoInts::Request::ConstSharedPtr request, AddTwoInts::Response::SharedPtr response) {
      response->sum = request->a + request->b;
    });
  std::vector<std::shared_ptr<rclcpp_action::ServerGoalHandle<Fibonacci>>> goals;
  auto action = rclcpp_action::create_server<Fibonacci>(
    node, "fibonacci",
    [](const auto &, const auto &) {return rclcpp_action::GoalResponse::ACCEPT_AND_EXECUTE;},
    [](const auto &) {return rclcpp_action::CancelResponse::ACCEPT;},
    [&goals](const auto & handle) {goals.push_back(handle);});
  auto worker = node->create_wall_timer(20ms, [&goals]() {
      for (auto & handle : goals) {
        auto feedback = std::make_shared<Fibonacci::Feedback>();
        feedback->sequence = {0, 1, 1};
        auto result = std::make_shared<Fibonacci::Result>();
        result->sequence = {0, 1, 1, 2, 3};
        if (handle->is_canceling()) {
          handle->canceled(result);
        } else {
          handle->publish_feedback(feedback);
          handle->succeed(result);
        }
      }
      goals.clear();
    });
  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(node);
  auto end = Clock::now() + std::chrono::duration<double>(seconds);
  int64_t start = now_ns(), next = start;
  while (rclcpp::ok() && Clock::now() < end) {
    guarded([&]() {executor.spin_once(100ms);});
    if (now_ns() >= next) {
      std::printf(
        "peer t=%.0f rss=%ld heap=%zu fd=%ld threads=%ld\n", (now_ns() - start) / 1e9, rss_kb(),
        mallinfo2().uordblks / 1024, entries("/proc/self/fd"), entries("/proc/self/task"));
      std::fflush(stdout);
      next += int64_t(environment("REPORT", 10) * 1e9);
    }
  }
}

// ノードを1つ、ひと通りの部品を付けて作り、少し動かして壊す
static void churn_once(unsigned long round)
{
  rclcpp::executors::SingleThreadedExecutor executor;
  std::string name = "churn_" + std::to_string(round % 7);
  if (round % 4 == 0) {
    auto node = std::make_shared<rclcpp_lifecycle::LifecycleNode>(name);
    executor.add_node(node->get_node_base_interface());
    node->configure();
    auto publisher = node->create_publisher<JointState>("churn", 10);
    node->activate();
    publisher->publish(JointState());
    executor.spin_some();
    node->deactivate();
    node->cleanup();
    node->shutdown();
    return;
  }
  auto node = std::make_shared<rclcpp::Node>(name);
  int fired = 0;
  auto group = node->create_callback_group(rclcpp::CallbackGroupType::Reentrant);
  auto timer = node->create_wall_timer(1ms, [&fired]() {fired++;}, group);
  auto publisher = node->create_publisher<JointState>("churn", 10);
  auto subscription = node->create_subscription<JointState>("churn", 10, [](JointState::ConstSharedPtr) {});
  auto service = node->create_service<AddTwoInts>(
    "churn_add", [](AddTwoInts::Request::ConstSharedPtr, AddTwoInts::Response::SharedPtr) {});
  auto client = rclcpp_action::create_client<Fibonacci>(node, "fibonacci");
  node->declare_parameter("gain", 1.0);
  node->set_parameter(rclcpp::Parameter("gain", double(round)));
  executor.add_node(node);
  publisher->publish(JointState());
  RCLCPP_INFO(node->get_logger(), "churn %lu", round);
  executor.spin_some(5ms);
}

static void run_robot(double seconds)
{
  auto node = std::make_shared<rclcpp::Node>("robot");
  const double rate = environment("RATE", 1000), churn_rate = environment("CHURN", 10);
  std::atomic<unsigned long> sent{0}, echoed{0}, lost{0}, requested{0}, answered{0}, goals{0}, results{0},
    logged{0}, churned{0};
  Worst late, round_trip;
  int64_t expected = 0, last = 0;

  auto command = node->create_publisher<JointState>("command", 10);
  JointState message;
  message.name = {"left_front", "right_front", "left_rear", "right_rear"};
  message.position.resize(4);
  message.velocity.resize(4);
  auto state = node->create_subscription<JointState>("state", 10, [&](JointState::ConstSharedPtr echo) {
        int64_t stamp = int64_t(echo->effort[0]);
        round_trip.add(now_ns() - stamp);
        int64_t number = int64_t(echo->position[0]);
        if (last && number > last + 1) {lost += number - last - 1;}
        last = number;
        echoed++;
      });
  const auto period = std::chrono::nanoseconds(int64_t(1e9 / rate));
  auto control = node->create_wall_timer(period, [&]() {
        int64_t now = now_ns();
        if (expected) {late.add(now - expected);}
        expected = now + period.count();
        message.header.stamp = node->now();
        message.position[0] = double(++sent);
        message.effort = {double(now)};
        command->publish(message);
      });

  auto add = node->create_client<AddTwoInts>("add");
  auto fibonacci = rclcpp_action::create_client<Fibonacci>(node, "fibonacci");
  auto caller = node->create_wall_timer(20ms, [&]() {
        if (!add->service_is_ready()) {return;}
        auto request = std::make_shared<AddTwoInts::Request>();
        request->a = requested++;
        add->async_send_request(request, [&answered](rclcpp::Client<AddTwoInts>::SharedFuture) {answered++;});
      });
  auto planner = node->create_wall_timer(100ms, [&]() {
        if (!fibonacci->action_server_is_ready()) {return;}
        rclcpp_action::Client<Fibonacci>::SendGoalOptions options;
        bool cancel = goals++ % 5 == 0;
        options.goal_response_callback = [&, cancel](const auto & handle) {
            if (cancel && handle) {
              try {fibonacci->async_cancel_goal(handle);} catch (const std::exception &) {}
            }
          };
        options.result_callback = [&results](const auto &) {results++;};
        Fibonacci::Goal goal;
        goal.order = 5;
        fibonacci->async_send_goal(goal, options);
      });
  node->declare_parameter("speed", 0.0);
  auto tuner = node->create_wall_timer(50ms, [&]() {
        node->set_parameter(rclcpp::Parameter("speed", node->get_parameter("speed").as_double() + 1.0));
      });
  auto logger = node->create_wall_timer(10ms, [&]() {
        RCLCPP_INFO(node->get_logger(), "position %.3f sent %lu", message.position[0], sent.load());
        RCLCPP_DEBUG(node->get_logger(), "not shown %lu", logged.load());
        logged++;
      });

  // PARTS="service log" のように挙げると、それだけを動かす。増え続けるものがあるとき、どの操作かを切り分ける。
  if (const char * parts = std::getenv("PARTS")) {
    std::pair<const char *, rclcpp::TimerBase::SharedPtr> all[] = {
      {"command", control}, {"service", caller}, {"action", planner}, {"parameter", tuner}, {"log", logger}};
    for (auto & [name, timer] : all) {if (!std::strstr(parts, name)) {timer->cancel();}}
  }

  std::atomic<bool> running{true};
  std::thread churn([&]() {
      while (running && churn_rate > 0) {
        guarded([&]() {churn_once(churned++);});
        std::this_thread::sleep_for(std::chrono::duration<double>(1 / churn_rate));
      }
    });
  int64_t start = now_ns();
  auto report = [&]() {
      std::printf(
        "robot t=%.0f rss=%ld heap=%zu fd=%ld threads=%ld sent=%lu echoed=%lu lost=%lu service=%lu/%lu "
        "action=%lu/%lu log=%lu churn=%lu late_us=%.0f rtt_us=%.0f errors=%lu\n",
        (now_ns() - start) / 1e9, rss_kb(), mallinfo2().uordblks / 1024, entries("/proc/self/fd"),
        entries("/proc/self/task"), sent.load(), echoed.load(), lost.load(), answered.load(), requested.load(),
        results.load(), goals.load(), logged.load(), churned.load(), late.take_us(), round_trip.take_us(),
        errors.load());
      std::fflush(stdout);
    };
  auto reporter = node->create_wall_timer(
    std::chrono::nanoseconds(int64_t(environment("REPORT", 10) * 1e9)), report);

  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(node);
  auto end = Clock::now() + std::chrono::duration<double>(seconds);
  while (rclcpp::ok() && Clock::now() < end) {guarded([&]() {executor.spin_once(100ms);});}
  report();
  running = false;
  churn.join();
}

int main(int argc, char ** argv)
{
  rclcpp::init(argc, argv);
  std::string role = argc > 1 ? argv[1] : "robot";
  double seconds = argc > 2 ? std::atof(argv[2]) : 10;
  try {
    if (role == "peer") {run_peer(seconds);} else {run_robot(seconds);}
  } catch (const std::exception &) {
    // 初期化の途中で Ctrl-C を受けると、rclcpp はノードなどの生成で例外を投げる。止まる途中なので異常ではない。
    if (rclcpp::ok()) {throw;}
  }
  rclcpp::shutdown();
  std::printf("%s finished\n", role.c_str());
}
