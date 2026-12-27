// 乱数で作ったパラメータファイルを C版と Rust版の librcl_yaml_param_parser.so に読ませ、結果を比べる。
//   yaml <C版.so> <Rust版.so> [種] [件数]        yaml -p <.so> <種> <番号>   1件の入力と結果を表示
// 上流には落ちる入力があるので、読むのは子プロセス。落ちたら次の件から続ける。
#define _GNU_SOURCE
#include <dlfcn.h>
#include <inttypes.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>
#include "rcl_yaml_param_parser/parser.h"
#include "rcutils/error_handling.h"

static __typeof__(&rcl_yaml_node_struct_init) node_init;
static __typeof__(&rcl_yaml_node_struct_copy) node_copy;
static __typeof__(&rcl_yaml_node_struct_fini) node_fini;
static __typeof__(&rcl_yaml_node_struct_get) node_get;
static __typeof__(&rcl_parse_yaml_file) parse_file;
static __typeof__(&rcl_parse_yaml_value) parse_value;

static void load(const char * path)
{
  void * library = dlopen(path, RTLD_NOW | RTLD_LOCAL);
  if (!library) {puts(dlerror()); exit(2);}
  node_init = dlsym(library, "rcl_yaml_node_struct_init");
  node_copy = dlsym(library, "rcl_yaml_node_struct_copy");
  node_fini = dlsym(library, "rcl_yaml_node_struct_fini");
  node_get = dlsym(library, "rcl_yaml_node_struct_get");
  parse_file = dlsym(library, "rcl_parse_yaml_file");
  parse_value = dlsym(library, "rcl_parse_yaml_value");
}

// ---- 乱数と入力の生成 ----
static uint64_t state;
static unsigned rnd(unsigned n)
{
  state ^= state << 13; state ^= state >> 7; state ^= state << 17;
  return (unsigned)((state >> 20) % n);
}
#define PICK(array) array[rnd(sizeof(array) / sizeof(*array))]

static char doc[1 << 16];
static size_t length;
static void put(const char * format, ...)
{
  va_list args;
  va_start(args, format);
  length += vsnprintf(doc + length, sizeof(doc) - length, format, args);
  va_end(args);
  if (length > sizeof(doc) - 4096) {length = sizeof(doc) - 4096;}
}

static const char * INTS[] = {"0", "1", "-3", "+7", "42", "0x1F", "-0x10", "017", "0b101", "0B11", "-0b1",
  "9223372036854775807", "9223372036854775808", "-9223372036854775808", "1_000", "0o17", "08"};
static const char * DOUBLES[] = {"1.5", "-0.25", ".5", "5.", "1e3", "1E-3", "1e400", "1e-400", ".inf", "-.INF",
  "+.inf", ".nan", ".NaN", "inf", "nan", "0x1.8p3", "1.2.3", "1e", "3.141592653589793238"};
static const char * BOOLS[] = {"true", "True", "TRUE", "false", "yes", "No", "on", "OFF", "y", "N", "tRue"};
static const char * STRINGS[] = {"foo", "a b", "''", "\"\"", "'1'", "\"2.5\"", "\"tr\\u00fce\"", "'it''s'", "~",
  "null", "", "/a/b", "x#y", "日本", "-", "a:b", "!!str 12", "!!int 12", "!!int x", "!!float 3", "!!bool yes",
  "!!binary aGVsbG8=", "!!binary '*'", "!foo bar", "|\n          text\n          more", ">\n          folded\n          line",
  "2024-01-01", "1 2", "0b", "0x", "@x", "%y", "\"\\x00z\"", "&anchor v", "*anchor"};
static const char * scalar(int kind)
{
  switch (kind) {
    case 0: return PICK(INTS);
    case 1: return PICK(DOUBLES);
    case 2: return PICK(BOOLS);
    default: return PICK(STRINGS);
  }
}

static void value(int indent)
{
  int kind = rnd(4), shape = rnd(8), count = rnd(6);
  if (shape < 5) {
    put(" %s\n", scalar(kind));
  } else if (shape < 7) {
    put(" [");
    for (int i = 0; i < count; i++) {put("%s%s", i ? ", " : "", scalar(rnd(9) ? kind : (int)rnd(4)));}
    put("]\n");
  } else {
    put("\n");
    for (int i = 0; i < count; i++) {put("%*s- %s\n", indent + 2, "", scalar(rnd(9) ? kind : (int)rnd(4)));}
  }
}

static const char * KEYS[] = {"a", "b", "gain", "use_sim_time", "x.y", "\"q\"", "1", "a", "long_parameter_name", "/s", "ros__parameters", "''"};
static void parameters(int indent, int depth)
{
  for (int i = rnd(5) + (rnd(12) != 0); i > 0; i--) {
    put("%*s%s:", indent, "", PICK(KEYS));
    if (depth < 3 && rnd(4) == 0) {
      put("\n");
      parameters(indent + 2, depth + 1);
    } else {
      value(indent);
    }
  }
}

static const char * NODES[] = {"node", "/node", "/**", "/*", "/ns", "ns/", "/a/b", "n1", "node", "\"/q\"", "/", "*"};
static void nodes(int indent, int depth)
{
  for (int i = 1 + rnd(3); i > 0; i--) {
    put("%*s%s:\n", indent, "", PICK(NODES));
    if (depth < 3 && rnd(4) == 0) {
      nodes(indent + 2, depth + 1);
    } else {
      if (rnd(40)) {put("%*sros__parameters:\n", indent + 2, "");}
      parameters(indent + 4, 0);
    }
  }
}

static const char * NOISE[] = {":", " ", "\n", "-", "[", "]", "{", "}", ",", "'", "\"", "#", "\t", "&a", "*a", "---\n", "...\n", "!!", "%", "  ", "\x01", "\xff"};
static void generate(uint64_t seed, int file)
{
  state = seed * 0x9E3779B97F4A7C15ull + (uint64_t)file * 77777 + 1;
  for (int i = 0; i < 4; i++) {rnd(2);}
  length = 0;
  nodes(0, 0);
  for (int i = rnd(6) ? 0 : 1 + rnd(3); i > 0; i--) {
    size_t at = rnd((unsigned)length + 1);
    if (rnd(3) == 0 && at < length) {
      memmove(doc + at, doc + at + 1, length - at);
      length--;
    } else {
      const char * noise = PICK(NOISE);
      size_t size = strlen(noise);
      memmove(doc + at + size, doc + at, length - at + 1);
      memcpy(doc + at, noise, size);
      length += size;
    }
  }
  doc[length] = 0;
}

// ---- 結果の書き出し ----
static char out[1 << 20];
static size_t written;
static void record(const char * format, ...)
{
  va_list args;
  va_start(args, format);
  written += vsnprintf(out + written, sizeof(out) - written, format, args);
  va_end(args);
  if (written > sizeof(out) - 8192) {written = sizeof(out) - 8192;}
}

static void record_error(void)
{
  // 末尾の位置（, at ファイル:行）は両者で違うので落とす。
  char message[2048];
  snprintf(message, sizeof(message), "%.700s", rcutils_get_error_string().str);
  char * at;
  while ((at = strstr(message, ", at "))) {
    size_t skip = 5 + strcspn(at + 5, ":");
    if (at[skip] == ':') {skip += 1 + strspn(at + skip + 1, "0123456789");}
    memmove(at, at + skip, strlen(at + skip) + 1);
  }
  record("error[%s]\n", rcutils_error_is_set() ? message : "");
  rcutils_reset_error();
}

static void record_variant(const rcl_variant_t * v)
{
  if (v->bool_value) {record(" bool %d", *v->bool_value);}
  if (v->integer_value) {record(" int %" PRId64, *v->integer_value);}
  if (v->double_value) {record(" double %a", *v->double_value);}
  if (v->string_value) {record(" string <%s>", v->string_value);}
#define ARRAY(member, name, format) \
  if (v->member) { \
    record(" " name "[%zu]", v->member->size); \
    for (size_t i = 0; i < v->member->size; i++) {record(" " format, v->member->values[i]);} \
  }
  ARRAY(byte_array_value, "bytes", "%02x")
  ARRAY(bool_array_value, "bools", "%d")
  ARRAY(integer_array_value, "ints", "%" PRId64)
  ARRAY(double_array_value, "doubles", "%a")
  if (v->string_array_value) {
    record(" strings[%zu]", v->string_array_value->size);
    for (size_t i = 0; i < v->string_array_value->size; i++) {record(" <%s>", v->string_array_value->data[i]);}
  }
  record("\n");
}

static void record_params(const rcl_params_t * params)
{
  for (size_t i = 0; i < params->num_nodes; i++) {
    record("node <%s>\n", params->node_names[i]);
    for (size_t j = 0; j < params->params[i].num_params; j++) {
      record("  <%s>", params->params[i].parameter_names[j] ? params->params[i].parameter_names[j] : "(null)");
      record_variant(&params->params[i].parameter_values[j]);
    }
  }
}

static char path[64];
static void run(uint64_t seed, int verbose)
{
  written = 0;
  out[0] = 0;
  rcl_params_t * params = node_init(rcutils_get_default_allocator());
  bool parsed = false;
  for (int file = 0; file < 1 + (seed % 5 == 0); file++) {
    generate(seed, file);
    if (verbose) {printf("---- file %d\n%s\n", file, doc);}
    FILE * f = fopen(path, "w");
    fwrite(doc, 1, length, f);
    fclose(f);
    parsed = parse_file(path, params);
    record("file %d\n", parsed);
    record_error();
    if (!parsed) {break;}
  }
  // 失敗したあとの中身は途中までの状態なので、解放できることだけを見る。
  if (parsed) {
    for (int i = rnd(4); i > 0; i--) {
      const char * node = PICK(NODES), * name = PICK(KEYS), * text = scalar(rnd(4));
      if (verbose) {printf("value: %s %s <%s>\n", node, name, text);}
      bool ok = parse_value(node, name, text, params);
      record("value %d\n", ok);
      record_error();
      if (ok) {record_variant(node_get(node, name, params));}
    }
    record_params(params);
    rcl_params_t * copy = node_copy(params);
    record("copy %d\n", copy != NULL);
    if (copy) {
      record_params(copy);
      node_fini(copy);
    }
  }
  node_fini(params);
}

// ---- 比較 ----
#define CRASHED 1
#define FIXED 1  // Rust版が、上流では範囲外に書く入力を断った（docs/DEVIATIONS.md）
static uint64_t hash(void)
{
  uint64_t h = 14695981039346656037ull;
  for (size_t i = 0; i < written; i++) {h = (h ^ (unsigned char)out[i]) * 1099511628211ull;}
  return (h & ~3ull) | 2 | (strstr(out, "Cannot have a value before ros__parameters") ? FIXED : 0);
}

static void run_all(const char * library, uint64_t seed, long count, uint64_t * results)
{
  volatile long * current = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
  while (*current < count) {
    pid_t child = fork();
    if (child == 0) {
      snprintf(path, sizeof(path), "/dev/shm/yaml_fuzz_%d", getpid());
      if (!freopen("/dev/null", "w", stderr)) {_exit(2);}
      load(library);
      for (; *current < count; ++*current) {
        alarm(5);
        run(seed + *current, 0);
        results[*current] = hash();
      }
      unlink(path);
      _exit(0);
    }
    int status;
    waitpid(child, &status, 0);
    if (WIFSIGNALED(status)) {
      snprintf(path, sizeof(path), "/dev/shm/yaml_fuzz_%d", child);
      unlink(path);
      results[(*current)++] = CRASHED;
    }
  }
}

int main(int argc, char ** argv)
{
  if (argc > 4 && !strcmp(argv[1], "-p")) {
    snprintf(path, sizeof(path), "/dev/shm/yaml_fuzz_%d", getpid());
    load(argv[2]);
    run(strtoull(argv[3], NULL, 0) + strtoull(argv[4], NULL, 0), 1);
    printf("---- result\n%s", out);
    unlink(path);
    return 0;
  }
  uint64_t seed = argc > 3 ? strtoull(argv[3], NULL, 0) * 1000000000 : 0;
  long count = argc > 4 ? atol(argv[4]) : 300000;
  uint64_t * results[2];
  pid_t workers[2];
  for (int i = 0; i < 2; i++) {
    results[i] = mmap(NULL, count * sizeof(uint64_t), PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    if ((workers[i] = fork()) == 0) {
      run_all(argv[1 + i], seed, count, results[i]);
      _exit(0);
    }
  }
  for (int i = 0; i < 2; i++) {waitpid(workers[i], NULL, 0);}
  long differences = 0, fixed = 0, crashes[2] = {0, 0};
  for (long i = 0; i < count; i++) {
    for (int k = 0; k < 2; k++) {crashes[k] += results[k][i] == CRASHED;}
    if (results[0][i] == results[1][i] || results[0][i] == CRASHED) {continue;}
    if (results[1][i] & FIXED) {
      fixed++;
    } else if (++differences <= 8) {
      printf("差: -p <.so> %" PRIu64 " %ld\n", seed, i);
    }
  }
  printf(
    "yaml: %ld 件、差 %ld、意図した違い %ld、異常終了 C=%ld Rust=%ld\n", count, differences, fixed, crashes[0], crashes[1]);
  return differences || crashes[1];
}
