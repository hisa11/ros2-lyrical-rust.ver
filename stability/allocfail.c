// LD_PRELOAD して、呼び出したスレッドのメモリ確保を失敗させる。nomem.cpp が dlsym で使う。
//   void allocfail_arm(long after, int core_only)  after 回目の確保を1回だけ失敗させる。
//                                                  core_only なら、置き換えた9ライブラリが直接呼んだ確保だけを数える
//   long allocfail_disarm(void)                    止めて、失敗させた回数を返す
// shared:
#define _GNU_SOURCE
#include <errno.h>
#include <link.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

extern void * __libc_malloc(size_t);
extern void * __libc_calloc(size_t, size_t);
extern void * __libc_realloc(void *, size_t);
extern void * __libc_memalign(size_t, size_t);

static __thread long left, injected;
static __thread int armed, core;

// 9ライブラリの番地の範囲。最初に arm したときに調べる
static struct {uintptr_t start, end;} ranges[16];
static int range_count;

static int note_range(struct dl_phdr_info * info, size_t size, void * data)
{
  static const char * const names[] = {
    "/librcutils.so", "/librosidl_runtime_c.so", "/librmw.so", "/librmw_implementation.so", "/librcl.so",
    "/librcl_yaml_param_parser.so", "/librcl_logging_interface.so", "/librcl_action.so", "/librcl_lifecycle.so"};
  (void)size; (void)data;
  for (size_t i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
    if (!strstr(info->dlpi_name, names[i]) || range_count == 16) {continue;}
    uintptr_t end = 0;
    for (int j = 0; j < info->dlpi_phnum; j++) {
      if (info->dlpi_phdr[j].p_type == PT_LOAD) {
        uintptr_t top = info->dlpi_addr + info->dlpi_phdr[j].p_vaddr + info->dlpi_phdr[j].p_memsz;
        if (top > end) {end = top;}
      }
    }
    ranges[range_count].start = info->dlpi_addr;
    ranges[range_count++].end = end;
  }
  return 0;
}

void allocfail_arm(long after, int core_only)
{
  if (!range_count) {dl_iterate_phdr(note_range, NULL);}
  left = after; injected = 0; core = core_only; armed = 1;
}
long allocfail_disarm(void) {armed = 0; return injected;}

static int from_core(const void * caller)
{
  for (int i = 0; i < range_count; i++) {
    if ((uintptr_t)caller - ranges[i].start < ranges[i].end - ranges[i].start) {return 1;}
  }
  return 0;
}

static int fail(const void * caller)
{
  if (!armed || (core && !from_core(caller)) || --left != 0) {return 0;}
  injected++;
  errno = ENOMEM;
  return 1;
}

#define FAIL() fail(__builtin_return_address(0))
void * malloc(size_t size) {return FAIL() ? NULL : __libc_malloc(size);}
void * calloc(size_t n, size_t size) {return FAIL() ? NULL : __libc_calloc(n, size);}
void * realloc(void * pointer, size_t size) {return size && FAIL() ? NULL : __libc_realloc(pointer, size);}
void * aligned_alloc(size_t alignment, size_t size) {return FAIL() ? NULL : __libc_memalign(alignment, size);}
int posix_memalign(void ** out, size_t alignment, size_t size)
{
  void * pointer = FAIL() ? NULL : __libc_memalign(alignment, size);
  if (!pointer) {return ENOMEM;}
  *out = pointer;
  return 0;
}
