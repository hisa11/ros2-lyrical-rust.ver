// LD_PRELOAD して、SIGABRT / SIGSEGV で終わるときに、その場所を標準エラーに出す。メモリを確保しない。
// shared:
#include <execinfo.h>
#include <signal.h>
#include <unistd.h>

static void report(int number)
{
  void * frames[48];
  int count = backtrace(frames, 48);
  if (write(2, "== trace\n", 9) < 0) {_exit(1);}
  backtrace_symbols_fd(frames, count, 2);
  signal(number, SIG_DFL);
  raise(number);
}

__attribute__((constructor)) static void install(void)
{
  void * frames[2];
  backtrace(frames, 2);  // libgcc を先に読み込ませる
  signal(SIGABRT, report);
  signal(SIGSEGV, report);
}
