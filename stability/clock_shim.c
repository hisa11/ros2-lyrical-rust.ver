// LD_PRELOAD して、プロセスから見える時刻をずらす。
//   CLOCK_FILE=<ファイル>  中身は実時刻のずれ（int64、ナノ秒）。書き換えると、動いている途中で時刻が飛ぶ。
// vDSO を通る clock_gettime も、共有ライブラリの関数として呼ばれるのでここへ来る。
// shared: -ldl
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

struct shared {_Atomic int64_t realtime;};
static struct shared nothing, * offsets = &nothing;
static int (* original)(clockid_t, struct timespec *);

__attribute__((constructor)) static void setup(void)
{
  original = dlsym(RTLD_NEXT, "clock_gettime");
  const char * path = getenv("CLOCK_FILE");
  int file = path ? open(path, O_RDONLY) : -1;
  if (file < 0) {return;}
  void * mapped = mmap(NULL, sizeof(struct shared), PROT_READ, MAP_SHARED, file, 0);
  if (mapped != MAP_FAILED) {offsets = mapped;}
  close(file);
}

int clock_gettime(clockid_t clock, struct timespec * now)
{
  if (!original) {original = dlsym(RTLD_NEXT, "clock_gettime");}
  int ret = original(clock, now);
  if (ret == 0 && (clock == CLOCK_REALTIME || clock == CLOCK_REALTIME_COARSE)) {
    int64_t t = now->tv_sec * 1000000000LL + now->tv_nsec + offsets->realtime;
    now->tv_sec = t / 1000000000LL;
    now->tv_nsec = t % 1000000000LL;
  }
  return ret;
}

int gettimeofday(struct timeval * now, void * zone)
{
  (void)zone;
  struct timespec t;
  int ret = clock_gettime(CLOCK_REALTIME, &t);
  now->tv_sec = t.tv_sec;
  now->tv_usec = t.tv_nsec / 1000;
  return ret;
}
