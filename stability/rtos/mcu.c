// マイコン側の模擬。FreeRTOS の上で、1kHz の制御タスクと micro-ROS のタスクを動かす。
//   mcu <シリアルのパス>
// /mcu/status（Quaternion）: x=通し番号 y=最後に受けた指令 z=制御周期の最大の遅れ[ms] w=空きヒープ[byte]
// /mcu/cmd（Int32）を受ける。200ms 届かなければ出力を止める（指令の監視）。
// Agent がいない間は待ち、戻ったら作り直す（micro-ROS の再接続の定石）。
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>

#include "FreeRTOS.h"
#include "task.h"

#include <geometry_msgs/msg/quaternion.h>
#include <rcl/rcl.h>
#include <rclc/executor.h>
#include <rclc/rclc.h>
#include <rmw_microros/rmw_microros.h>
#include <std_msgs/msg/int32.h>

static const char * serial_path;
static volatile int32_t command;
static volatile TickType_t command_at;
static volatile uint32_t worst_gap;
static volatile bool stopped = true;

void vApplicationMallocFailedHook(void)
{
  fprintf(stderr, "mcu: heap exhausted\n");
}

// ---- 1kHz の制御 ----

static void control_task(void * unused)
{
  (void)unused;
  TickType_t next = xTaskGetTickCount(), previous = next;
  for (;; ) {
    xTaskDelayUntil(&next, 1);
    TickType_t now = xTaskGetTickCount();
    uint32_t gap = now - previous;
    if (gap > worst_gap) {worst_gap = gap;}
    previous = now;
    bool timed_out = now - command_at > pdMS_TO_TICKS(200);
    if (timed_out != stopped) {
      stopped = timed_out;
    }
  }
}

// ---- シリアル（実機では UART + DMA）----

static int serial = -1;

static bool serial_open(struct uxrCustomTransport * transport)
{
  (void)transport;
  serial = open(serial_path, O_RDWR | O_NOCTTY | O_NONBLOCK);
  return serial >= 0;
}

static bool serial_close(struct uxrCustomTransport * transport)
{
  (void)transport;
  close(serial);
  serial = -1;
  return true;
}

static size_t serial_write(
  struct uxrCustomTransport * transport, const uint8_t * data, size_t length, uint8_t * error)
{
  (void)transport;
  size_t written = 0;
  for (int tries = 0; written < length && tries < 20; ) {
    ssize_t n = write(serial, data + written, length - written);
    if (n > 0) {
      written += (size_t)n;
    } else if (n < 0 && errno == EINTR) {
      continue;
    } else {
      ++tries;
      vTaskDelay(1);
    }
  }
  *error = written < length;
  return written;
}

static size_t serial_read(
  struct uxrCustomTransport * transport, uint8_t * data, size_t length, int timeout, uint8_t * error)
{
  (void)transport;
  TickType_t start = xTaskGetTickCount();
  for (;; ) {
    ssize_t n = read(serial, data, length);
    if (n > 0) {return (size_t)n;}
    if (n < 0 && errno == EINTR) {continue;}
    if ((int)(xTaskGetTickCount() - start) >= timeout) {
      *error = 1;
      return 0;
    }
    vTaskDelay(1);
  }
}

// ---- micro-ROS のメモリを FreeRTOS のヒープから取る ----

static void * heap_allocate(size_t size, void * state)
{
  (void)state;
  size_t * block = pvPortMalloc(size + 2 * sizeof(size_t));
  if (!block) {return NULL;}
  block[0] = size;
  return block + 2;
}
static void heap_free(void * pointer, void * state)
{
  (void)state;
  if (pointer) {vPortFree((size_t *)pointer - 2);}
}
static void * heap_reallocate(void * pointer, size_t size, void * state)
{
  void * larger = heap_allocate(size, state);
  if (larger && pointer) {
    size_t old = ((size_t *)pointer)[-2];
    memcpy(larger, pointer, old < size ? old : size);
    heap_free(pointer, state);
  }
  return larger;
}
static void * heap_zero_allocate(size_t count, size_t size, void * state)
{
  void * pointer = heap_allocate(count * size, state);
  if (pointer) {memset(pointer, 0, count * size);}
  return pointer;
}

// ---- micro-ROS ----

static rclc_support_t support;
static rcl_node_t node;
static rcl_publisher_t publisher;
static rcl_subscription_t subscription;
static rclc_executor_t executor;
static rcl_allocator_t allocator;
static std_msgs__msg__Int32 received;
static int32_t sequence;

static void on_command(const void * message)
{
  command = ((const std_msgs__msg__Int32 *)message)->data;
  command_at = xTaskGetTickCount();
}

static bool create_entities(void)
{
  rcl_ret_t ret = rclc_support_init(&support, 0, NULL, &allocator);
  if (ret != RCL_RET_OK) {return false;}
  node = rcl_get_zero_initialized_node();
  publisher = rcl_get_zero_initialized_publisher();
  subscription = rcl_get_zero_initialized_subscription();
  executor = rclc_executor_get_zero_initialized_executor();
  return rclc_node_init_default(&node, "mcu", "", &support) == RCL_RET_OK &&
         rclc_publisher_init_best_effort(
           &publisher, &node, ROSIDL_GET_MSG_TYPE_SUPPORT(geometry_msgs, msg, Quaternion), "mcu/status") == RCL_RET_OK &&
         rclc_subscription_init_best_effort(
           &subscription, &node, ROSIDL_GET_MSG_TYPE_SUPPORT(std_msgs, msg, Int32), "mcu/cmd") == RCL_RET_OK &&
         rclc_executor_init(&executor, &support.context, 1, &allocator) == RCL_RET_OK &&
         rclc_executor_add_subscription(&executor, &subscription, &received, on_command, ON_NEW_DATA) == RCL_RET_OK;
}

static void destroy_entities(void)
{
  // Agent がいなければ応答を待たない。
  rmw_context_t * context = rcl_context_get_rmw_context(&support.context);
  if (context) {(void)!rmw_uros_set_context_entity_destroy_session_timeout(context, 0);}
  (void)!rcl_subscription_fini(&subscription, &node);
  (void)!rcl_publisher_fini(&publisher, &node);
  (void)!rclc_executor_fini(&executor);
  (void)!rcl_node_fini(&node);
  (void)!rclc_support_fini(&support);
}

static void ros_task(void * unused)
{
  (void)unused;
  allocator = rcutils_get_zero_initialized_allocator();
  allocator.allocate = heap_allocate;
  allocator.deallocate = heap_free;
  allocator.reallocate = heap_reallocate;
  allocator.zero_allocate = heap_zero_allocate;
  if (!rcutils_set_default_allocator(&allocator)) {abort();}
  rmw_uros_set_custom_transport(true, NULL, serial_open, serial_close, serial_write, serial_read);

  unsigned connections = 0;
  for (;; ) {
    while (rmw_uros_ping_agent(100, 1) != RMW_RET_OK) {vTaskDelay(pdMS_TO_TICKS(100));}
    if (create_entities()) {
      fprintf(stderr, "mcu: connected %u free_heap %zu\n", ++connections, xPortGetFreeHeapSize());
      TickType_t next = xTaskGetTickCount(), checked = next;
      int missed = 0;
      while (missed < 3) {
        (void)!rclc_executor_spin_some(&executor, RCL_MS_TO_NS(1));
        geometry_msgs__msg__Quaternion status = {
          .x = ++sequence, .y = stopped ? -1 : command, .z = worst_gap, .w = (double)xPortGetFreeHeapSize()};
        (void)!rcl_publish(&publisher, &status, NULL);
        if (xTaskGetTickCount() - checked >= pdMS_TO_TICKS(500)) {
          checked = xTaskGetTickCount();
          missed = rmw_uros_ping_agent(100, 1) == RMW_RET_OK ? 0 : missed + 1;
        }
        if (xTaskDelayUntil(&next, pdMS_TO_TICKS(10)) == pdFALSE) {next = xTaskGetTickCount();}
      }
    }
    destroy_entities();
    fprintf(stderr, "mcu: disconnected free_heap %zu worst_gap %u\n", xPortGetFreeHeapSize(), (unsigned)worst_gap);
  }
}

int main(int argc, char ** argv)
{
  if (argc < 2) {return 2;}
  serial_path = argv[1];
  xTaskCreate(control_task, "control", configMINIMAL_STACK_SIZE, NULL, 5, NULL);
  xTaskCreate(ros_task, "micro_ros", 4 * configMINIMAL_STACK_SIZE, NULL, 2, NULL);
  vTaskStartScheduler();
  return 1;
}
