// C版とRust混在版の librcl.so を同じプロセスに読み込んで、同じ入力の結果を比べる。
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdarg.h>
#include <sys/stat.h>
#include <unistd.h>
#include "rcl/arguments.h"
#include "rcl/error_handling.h"
#include "rcl/expand_topic_name.h"
#include "rcl/lexer.h"
#include "rcl/lexer_lookahead.h"
#include "rcl/log_level.h"
#include "rcl/remap.h"
#include "rcl/security.h"
#include "rcl/validate_enclave_name.h"
#include "rcl/validate_topic_name.h"
#include "rcutils/logging.h"
#include "rcl_yaml_param_parser/parser.h"
#include "rcl/arguments_impl.h"

#define FNS(X) X(rcl_lexer_analyze) X(rcl_lexer_lookahead2_init) X(rcl_lexer_lookahead2_fini) \
  X(rcl_lexer_lookahead2_peek) X(rcl_lexer_lookahead2_peek2) X(rcl_lexer_lookahead2_accept) \
  X(rcl_lexer_lookahead2_expect) X(rcl_lexer_lookahead2_get_text) X(rcl_validate_topic_name) \
  X(rcl_validate_topic_name_with_size) X(rcl_topic_name_validation_result_string) \
  X(rcl_validate_enclave_name) X(rcl_validate_enclave_name_with_size) \
  X(rcl_enclave_name_validation_result_string) X(rcl_expand_topic_name) X(rcl_parse_arguments) \
  X(rcl_arguments_copy) X(rcl_arguments_fini) X(rcl_arguments_get_unparsed) \
  X(rcl_arguments_get_unparsed_ros) X(rcl_arguments_get_param_files) \
  X(rcl_arguments_get_param_overrides) X(rcl_arguments_get_log_levels) X(rcl_remove_ros_arguments) \
  X(rcl_remap_topic_name) X(rcl_remap_service_name) X(rcl_remap_node_name) \
  X(rcl_remap_node_namespace) X(rcl_log_levels_init) X(rcl_log_levels_copy) X(rcl_log_levels_fini) \
  X(rcl_log_levels_shrink_to_size) X(rcl_log_levels_add_logger_setting) \
  X(rcl_get_security_options_from_environment) X(rcl_get_secure_root) \
  X(rcl_arguments_get_count_unparsed) X(rcl_arguments_get_count_unparsed_ros) \
  X(rcl_arguments_get_param_files_count)
typedef struct {
#define X(f) __typeof__(&f) f;
  FNS(X)
#undef X
} api_t;
static api_t api[2];
static void load(api_t * a, const char * path) {
  void * h = dlopen(path, RTLD_NOW | RTLD_LOCAL);
  if (!h) {puts(dlerror()); exit(2);}
#define X(f) a->f = dlsym(h, #f); if (!a->f) {puts(#f); exit(2);}
  FNS(X)
#undef X
}

// ---- 乱数・記録 ----
static unsigned long long rng = 1;
static unsigned rnd(unsigned n) {
  rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
  return (unsigned)((rng >> 20) % n);
}
static char out[2][1 << 18];
static size_t len[2];
static int cur;
static void rec(const char * fmt, ...) {
  va_list ap; va_start(ap, fmt);
  len[cur] += vsnprintf(out[cur] + len[cur], sizeof(out[0]) - len[cur], fmt, ap);
  va_end(ap);
  if (len[cur] >= sizeof(out[0])) {puts("overflow"); exit(2);}
}
/// `, at <file>:<line>` を落として書く。
static void rec_norm(const char * tag, const char * s) {
  static char buf[8192]; size_t n = 0;
  while (*s && n + 1 < sizeof(buf)) {
    if (0 == strncmp(s, ", at ", 5)) {
      const char * p = s + 5; while (*p && *p != ':' && *p != ' ') p++;
      if (*p == ':') {p++; const char * d = p; while (*p >= '0' && *p <= '9') p++; if (p > d) {s = p; continue;}}
    }
    buf[n++] = *s++;
  }
  buf[n] = 0;
  rec("%s[%s]\n", tag, buf);
}
static void rec_err(void) {
  // 長い文は768文字で切れ、位置の長さの差が出るので、先頭だけを比べる。
  if (rcutils_error_is_set()) {char b[2048]; snprintf(b, sizeof b, "%.700s", rcutils_get_error_string().str); rec_norm("err", b);}
  rcutils_reset_error();
}

// ---- 数える・失敗するアロケータ（stateは見ない。C版のreallocは違うstateを渡す） ----
static long live[2], calls, fail_at = -1;
static int deny(void) {return fail_at >= 0 && calls++ == fail_at;}
static void * a_alloc(size_t n, void * s) {(void)s; if (deny()) return NULL; live[cur]++; return malloc(n);}
static void a_free(void * p, void * s) {(void)s; if (p) live[cur]--; free(p);}
static void * a_realloc(void * p, size_t n, void * s) {(void)s; if (deny()) return NULL; if (!p) live[cur]++; return realloc(p, n);}
static void * a_zalloc(size_t c, size_t n, void * s) {(void)s; if (deny()) return NULL; live[cur]++; return calloc(c, n);}
static rcl_allocator_t A = {a_alloc, a_free, a_realloc, a_zalloc, NULL};

static long scale = 1;
#define SC(n) (scale > 0 ? (n) * scale : (n) / -scale)
static long cases, diffs, known, hist[2000];
static int tally(int r) {if (cur) hist[r < 0 || r > 1999 ? 1999 : r]++; return r;}
static int skip_case;  // C版の既知の不具合を踏んだ
static const char * describe;
static void check(void) {
  cases++;
  // 漏れ（YAMLライブラリ側の既知のものを含む）は同じ数なら差としない。
  for (cur = 0; cur < 2; cur++) if (live[cur]) rec("LEAK %ld\n", live[cur]);
  cur = 0;
  if (skip_case) {skip_case = 0; known++;}
  else if (strcmp(out[0], out[1])) {
    if (++diffs <= 6) printf("---- %s fail_at=%ld\n== C\n%.3000s\n== Rust\n%.3000s\n", describe, fail_at, out[0], out[1]);
  }
  live[0] = live[1] = 0; len[0] = len[1] = 0; out[0][0] = out[1][0] = 0;
}
#define BOTH for (cur = 0; cur < 2; cur++) {calls = 0; api_t * L = &api[cur]; (void)L;
#define END } cur = 0; check();

// ---- 入力の生成 ----
static char text[4096];
static void pick(const char ** pieces, int n, int max, int raw) {
  size_t k = 0; int c = rnd(max + 1); text[0] = 0;
  while (c--) {
    if (raw && rnd(raw) == 0) {text[k++] = 1 + rnd(255); text[k] = 0;}
    else {const char * p = pieces[rnd(n)]; size_t m = strlen(p); if (rnd(8) == 0 && m) m = 1 + rnd(m); memcpy(text + k, p, m); k += m; text[k] = 0;}
  }
}
#define N(a) ((int)(sizeof(a) / sizeof(*a)))
static const char * LEX[] = {"rostopic://", "rosservice://", "__node", "__name", "__ns", ":=", ":", "/", "~/", "~", "_", "\\1", "\\9", "\\", "*", "**", ".", "foo", "bar1", "r", "7", "a_b", " ", "="};
static const char * NAMES[] = {"/", "~", "~/", "_", "{node}", "{ns}", "{namespace}", "{", "}", "{x}", "{yy}", "foo", "bar", "1", "a", " ", ".", "-", "{1", "{}"};

static void lexer_case(void) {
  BOTH
    rcl_lexeme_t t = 99; size_t l = 999;
    rcl_ret_t r = L->rcl_lexer_analyze(text, &t, &l); tally(t);
    out[cur][0] = r; out[cur][1] = t; out[cur][2] = (char)l; out[cur][3] = l >> 8; out[cur][4] = 0;
    // NULを含みうるので数値で比べる
    static struct {int r; int t; size_t l;} got[2];
    got[cur].r = r; got[cur].t = t; got[cur].l = l;
    out[cur][0] = 0;
    if (cur && (got[0].r != got[1].r || got[0].t != got[1].t || got[0].l != got[1].l)) {
      len[0] = len[1] = 0; cur = 0; rec("%s -> %d %d %zu\n", text, got[0].r, got[0].t, got[0].l);
      cur = 1; rec("%s -> %d %d %zu\n", text, got[1].r, got[1].t, got[1].l);
    }
  END
}
static void enumerate(const char * alphabet, int maxlen, void (*f)(void)) {
  int n = strlen(alphabet), idx[16] = {0}, l = 0;
  text[0] = 0; f();
  for (l = 1; l <= maxlen; l++) {
    memset(idx, 0, sizeof idx);
    for (;;) {
      for (int i = 0; i < l; i++) text[i] = alphabet[idx[i]];
      text[l] = 0; f();
      int i = 0; while (i < l && ++idx[i] == n) idx[i++] = 0;
      if (i == l) break;
    }
  }
}
static void validate_case(void) {
  static int full; size_t n = strlen(text);
  size_t sub = n ? rnd(n + 1) : 0; full = !full;
  BOTH
    int v = 77; size_t idx = 999; int r = L->rcl_validate_topic_name(text, &v, &idx); tally(v);
    int v2 = 77; size_t i2 = 999; int r2 = L->rcl_validate_topic_name_with_size(text, sub, &v2, &i2);
    int v3 = 77; int r3 = L->rcl_validate_topic_name(text, &v3, NULL);
    rec("%d %d %zu / %d %d %zu / %d %d\n", r, v, idx, r2, v2, i2, r3, v3);
  END
}
static void enclave_case(void) {
  size_t n = strlen(text), sub = n ? rnd(n + 1) : 0;
  BOTH
    int v = 77; size_t idx = 999; int r = L->rcl_validate_enclave_name(text, &v, &idx); tally(v);
    int v2 = 77; size_t i2 = 999; int r2 = L->rcl_validate_enclave_name_with_size(text, sub, &v2, &i2);
    int v3 = 77; int r3 = L->rcl_validate_enclave_name(text, &v3, NULL);
    rec("%d %d %zu / %d %d %zu / %d %d\n", r, v, idx, r2, v2, i2, r3, v3); rec_err();
  END
}
static void lookahead_case(void) {
  int ops[24], args[24], n = 1 + rnd(24);
  for (int i = 0; i < n; i++) {ops[i] = rnd(7); args[i] = rnd(23);}
  BOTH
    rcl_lexer_lookahead2_t b = {0};
    int r = L->rcl_lexer_lookahead2_init(&b, text, A); rec("init %d\n", r); rec_err();
    for (int i = 0; i < n && !r; i++) {
      rcl_lexeme_t t1 = 90, t2 = 91; const char * s = NULL; size_t l = 0; int q = -1;
      switch (ops[i]) {
        case 0: q = L->rcl_lexer_lookahead2_peek(&b, &t1); break;
        case 1: q = L->rcl_lexer_lookahead2_peek2(&b, &t1, &t2); break;
        case 2: q = L->rcl_lexer_lookahead2_accept(&b, &s, &l); break;
        case 3: q = L->rcl_lexer_lookahead2_accept(&b, NULL, NULL); break;
        case 4: q = L->rcl_lexer_lookahead2_expect(&b, args[i], &s, &l); break;
        case 5: q = L->rcl_lexer_lookahead2_accept(&b, &s, NULL); break;
        case 6: q = L->rcl_lexer_lookahead2_peek2(&b, args[i] & 1 ? &t1 : NULL, args[i] & 2 ? &t2 : NULL); break;
      }
      rec("%d:%d %d %d %ld %zu @%ld\n", ops[i], q, t1, t2, s ? (long)(s - text) : -1L, l, (long)(L->rcl_lexer_lookahead2_get_text(&b) - text));
      rec_err();
    }
    if (!r) rec("fini %d\n", L->rcl_lexer_lookahead2_fini(&b));
  END
}
static rcutils_string_map_t subs;
static void expand_case(void) {
  static const char * nodes[] = {"node", "my_node", "a", "1bad", "", "b d"};
  static const char * nss[] = {"/", "/ns", "/a/b", "ns", "", "/a/", "/1"};
  const char * node = nodes[rnd(100) < 90 ? rnd(3) : rnd(6)], * ns = nss[rnd(100) < 90 ? rnd(3) : rnd(7)];
  fail_at = rnd(4) == 0 ? (long)rnd(8) : -1;
  BOTH
    char * o = (char *)(rnd, "unset"); char * unset = o;
    int r = L->rcl_expand_topic_name(text, node, ns, &subs, A, &o);
    rec("%d %s\n", tally(r), o ? o : "(null)"); rec_err();
    if (o && o != unset) A.deallocate(o, NULL);
  END
  fail_at = -1;
}

// ---- ログの記録 ----
static int skip_next;
static void on_log(const rcutils_log_location_t * l, int sev, const char * name, rcutils_time_point_value_t t, const char * fmt, va_list * args) {
  (void)l; (void)t; static char b[8192]; va_list c; va_copy(c, *args); vsnprintf(b, sizeof b, fmt, c); va_end(c);
  if (skip_next && sev == RCUTILS_LOG_SEVERITY_DEBUG) {skip_next = 0; return;}  // C版は次の引数を表示する（既知の差）
  if (0 == strncmp(b, "Found remap rule", 16)) skip_next = 1;
  if (0 == strncmp(b, "Couldn't parse arg", 18)) b[600] = 0;
  rec("log %d %s ", sev, name); rec_norm("", b);
}
static void rec_params(const rcl_params_t * p) {
  if (!p) {rec("params null\n"); return;}
  for (size_t n = 0; n < p->num_nodes; n++) {
    rec("node %s\n", p->node_names[n]);
    for (size_t i = 0; i < p->params[n].num_params; i++) {
      const rcl_variant_t * v = &p->params[n].parameter_values[i];
      rec(" %s=", p->params[n].parameter_names[i]);
      if (v->bool_value) rec("b%d", *v->bool_value);
      if (v->integer_value) rec("i%ld", (long)*v->integer_value);
      if (v->double_value) rec("d%g", *v->double_value);
      if (v->string_value) rec("s%s", v->string_value);
      if (v->integer_array_value) for (size_t k = 0; k < v->integer_array_value->size; k++) rec(",%ld", (long)v->integer_array_value->values[k]);
      if (v->string_array_value) for (size_t k = 0; k < v->string_array_value->size; k++) rec(",%s", v->string_array_value->data[k]);
      rec("\n");
    }
  }
}
#define S(x) ((x) ? (x) : "(null)")
static void rec_args(const rcl_arguments_t * a) {
  const rcl_arguments_impl_t * i = a->impl;
  if (!i) {rec("impl null\n"); return;}
  rec("ros"); for (int k = 0; k < i->num_unparsed_ros_args; k++) rec(" %d", i->unparsed_ros_args[k]);
  rec(" null=%d\nuser", !i->unparsed_ros_args); for (int k = 0; k < i->num_unparsed_args; k++) rec(" %d", i->unparsed_args[k]);
  rec(" null=%d\nfiles", !i->unparsed_args); for (int k = 0; k < i->num_param_files_args; k++) rec(" %s", i->parameter_files[k]);
  rec(" null=%d\n", !i->parameter_files);
  for (int k = 0; k < i->num_remap_rules; k++) {
    rcl_remap_impl_t * r = i->remap_rules[k].impl;
    rec("remap %d %s|%s|%s\n", r->type, S(r->node_name), S(r->match), S(r->replacement));
  }
  rec("null=%d levels %d %zu %zu\n", !i->remap_rules, i->log_levels.default_logger_level, i->log_levels.num_logger_settings, i->log_levels.capacity_logger_settings);
  for (size_t k = 0; k < i->log_levels.num_logger_settings; k++) rec(" %s=%d\n", i->log_levels.logger_settings[k].name, i->log_levels.logger_settings[k].level);
  rec("%s|%s|%s|%d%d%d\n", S(i->external_log_file_name_prefix), S(i->external_log_config_file), S(i->enclave), i->log_stdout_disabled, i->log_rosout_disabled, i->log_ext_lib_disabled);
  rec_params(i->parameter_overrides);
}
static void rec_levels(api_t * L, rcl_log_levels_t * l) {
  rec("L %d %zu %zu null=%d", l->default_logger_level, l->num_logger_settings, l->capacity_logger_settings, !l->logger_settings);
  for (size_t k = 0; k < l->num_logger_settings; k++) rec(" %s=%d", l->logger_settings[k].name, l->logger_settings[k].level);
  rec(" fini=%d\n", L->rcl_log_levels_fini(l));
}

static const char * VALUES[] = {
  "foo:=bar", "/foo:=/bar", "~/x:=y", "__ns:=/a/b", "__ns:=/a/b/", "__ns:=a", "__ns:=/a//b", "__ns:=", "__node:=nn", "__name:=1", "__name:=a/b",
  "node:__ns:=/c", "node:foo:=bar", "rostopic://foo:=bar", "rosservice:///foo:=/srv", "foo:=\\1", "*:=a", "**:=a", "a*:=b", "foo:=", ":=foo", "foo:bar", "foo/:=a", "foo:=a/", "foo:=/a/b/c",
  "p:=1", "p:=1.5", "p:=true", "p:=[1, 2]", "p:=['a','b']", "p:=[1,'a']", "a.b.c:=str", "a/b.c:=x", "node:p:=3", "node:a.b:=4", "node:foo:p:=1", "p.:=1", ".p:=1", "p:={a: 1}", "p:=[", "p:=", "*:p:=1", "p*:=1",
  "debug", "INFO", "Warn", "bogus", "rcl:=debug", "rcl:=info", "a.b.c:=error", "a b:=fatal", ":=debug", "rcl:=bogus", "rcl:=debug:=info", "rcl:=", "x:=y:=z", "", "unset", "unknown:=unset",
  "/enclave", "prefix", "/tmp/log.cfg", "--", "--ros-args", "-r", "-e", "PARAMS_OK", "PARAMS_BAD", "/nonexistent.yaml", "arg", "-x", "\xe3\x81\x82", "a\xff:=b"};
static const char * FLAGS[] = {"--ros-args", "--ros-args", "--", "--param", "-p", "--params-file", "--remap", "-r", "--enclave", "-e", "--log-level", "--log-file-name", "--log-config-file",
  "--enable-stdout-logs", "--disable-stdout-logs", "--enable-rosout-logs", "--disable-rosout-logs", "--enable-external-lib-logs", "--disable-external-lib-logs", "--disable-foo", "--enable-", "--params", "-pp"};
static char okfile[256], badfile[256];

static void arguments_case(int failing) {
  static char store[24][512]; const char * argv[25]; int argc = rnd(100) < 70 ? rnd(8) : rnd(24), ros = 0, k;
  static char desc[8192]; size_t d = 0; desc[0] = 0;
  for (k = 0; k < argc; k++) {
    const char * s;
    if (!ros) s = rnd(3) == 0 ? "--ros-args" : rnd(4) ? VALUES[rnd(N(VALUES))] : FLAGS[rnd(N(FLAGS))];
    else if (ros == 2) {
      // 直前のフラグに合いそうな値を多めに選ぶ
      const char * f = argv[k - 1];
      if (rnd(5) == 0) {pick(LEX, N(LEX), 6, 12); s = text;}
      else if (rnd(6) == 0) s = VALUES[rnd(N(VALUES))];
      else if (strstr(f, "-params-file")) s = rnd(5) ? "PARAMS_OK" : "PARAMS_BAD";
      else if (strstr(f, "-log-level")) s = VALUES[43 + rnd(14)];
      else if (!strcmp(f, "-p") || !strcmp(f, "--param")) s = VALUES[25 + rnd(18)];
      else s = VALUES[rnd(25)];
    } else s = FLAGS[rnd(N(FLAGS))];
    if (!strcmp(s, "PARAMS_OK")) s = okfile;
    if (!strcmp(s, "PARAMS_BAD")) s = badfile;
    snprintf(store[k], sizeof store[k], "%s", s); argv[k] = store[k];
    if (!strcmp(s, "--ros-args")) ros = 1; else if (ros == 2) ros = 1; else if (ros == 1 && !strcmp(s, "--")) ros = 0;
    else if (ros == 1 && (!strncmp(s, "--par", 5) || !strncmp(s, "--re", 4) || !strncmp(s, "--log", 5) || !strcmp(s, "--enclave") || (s[0] == '-' && s[1] != '-'))) ros = 2;
    d += snprintf(desc + d, sizeof desc - d, "<%s> ", store[k]);
  }
  argv[argc] = NULL; describe = desc;
  int debug = rnd(2); rcutils_logging_set_logger_level("rcl", debug ? RCUTILS_LOG_SEVERITY_DEBUG : RCUTILS_LOG_SEVERITY_WARN);
  fail_at = failing ? (long)rnd(20 + argc * 6) : -1;
  static const char * topics[] = {"/foo", "/bar", "/node/x", "/a", "/ns/foo", "/"};
  const char * topic = topics[rnd(6)], * node = rnd(2) ? "node" : "other", * ns = rnd(2) ? "/" : "/ns";
  int with_global = rnd(3) == 0;
  BOTH
    skip_next = 0;
    rcl_arguments_t a = rcutils_get_error_state ? (rcl_arguments_t){0} : (rcl_arguments_t){0};
    int r = L->rcl_parse_arguments(argc, argv, A, &a); rec("parse %d\n", tally(r)); rec_err(); rec_args(&a);
    if (failing) {rec("calls-after %d\n", calls > fail_at);}
    if (r == RCL_RET_OK) {
      rec("%d %d %d\n", L->rcl_arguments_get_count_unparsed(&a), L->rcl_arguments_get_count_unparsed_ros(&a), L->rcl_arguments_get_param_files_count(&a));
      rcl_arguments_t c = {0};
      r = L->rcl_arguments_copy(&a, &c); rec("copy %d\n", r); rec_err(); rec_args(&c);
      if (cur == 0 && c.impl && a.impl->parameter_overrides && !c.impl->parameter_overrides) skip_case = 1;
      if (c.impl) rec("fini %d\n", L->rcl_arguments_fini(&c));
      rcl_log_levels_t l = {0}; r = L->rcl_arguments_get_log_levels(&a, &l); rec("levels %d\n", r); rec_err(); rec_levels(L, &l); rec_err();
      int * ix = NULL; r = L->rcl_arguments_get_unparsed(&a, A, &ix); rec("unparsed %d %d\n", r, ix ? ix[0] : -1); if (ix) A.deallocate(ix, NULL);
      ix = NULL; r = L->rcl_arguments_get_unparsed_ros(&a, A, &ix); rec("ros %d %d\n", r, ix ? ix[0] : -1); if (ix) A.deallocate(ix, NULL);
      char ** files = NULL; r = L->rcl_arguments_get_param_files(&a, A, &files); rec("files %d %d\n", r, !files);
      if (files) {for (int q = 0; q < a.impl->num_param_files_args; q++) {rec("%s\n", files[q]); A.deallocate(files[q], NULL);} A.deallocate(files, NULL);}
      rcl_params_t * p = NULL; r = L->rcl_arguments_get_param_overrides(&a, &p); rec("over %d\n", r); rec_params(p); if (p) rcl_yaml_node_struct_fini(p);
      int nc = -7; const char ** nv = NULL; r = L->rcl_remove_ros_arguments(argv, &a, A, &nc, &nv); rec("remove %d %d", r, nc);
      for (int q = 0; nv && q < nc; q++) rec(" %s", nv[q]); rec("\n"); if (nv) A.deallocate(nv, NULL);
      rcl_arguments_t none = {0}, * g = with_global ? &a : NULL, * loc = with_global ? &none : &a;
      char * o = NULL;
      r = L->rcl_remap_topic_name(loc, g, topic, node, ns, A, &o); rec("topic %d %s\n", r, S(o)); rec_err(); A.deallocate(o, NULL); o = NULL;
      r = L->rcl_remap_service_name(loc, g, topic, node, ns, A, &o); rec("service %d %s\n", r, S(o)); rec_err(); A.deallocate(o, NULL); o = NULL;
      r = L->rcl_remap_node_name(loc, g, node, A, &o); rec("node %d %s\n", r, S(o)); rec_err(); A.deallocate(o, NULL); o = NULL;
      r = L->rcl_remap_node_namespace(loc, g, node, A, &o); rec("ns %d %s\n", r, S(o)); rec_err(); A.deallocate(o, NULL);
      rec("fini %d\n", L->rcl_arguments_fini(&a)); rec("again %d\n", L->rcl_arguments_fini(&a)); rec_err();
    }
  END
  fail_at = -1;
}

static void levels_case(void) {
  static const char * names[] = {"a", "b", "rcl", "", "a.b"};
  int cap = rnd(4), n = rnd(8), op[8], nm[8], lv[8]; for (int i = 0; i < n; i++) {op[i] = rnd(6); nm[i] = rnd(5); lv[i] = rnd(6) * 10;}
  fail_at = rnd(3) == 0 ? (long)rnd(8) : -1;
  BOTH
    rcl_log_levels_t l = {0}, c = {0};
    rec("init %d\n", L->rcl_log_levels_init(&l, &A, cap)); rec_err();
    for (int i = 0; i < n; i++) {
      if (op[i] < 4) rec("add %d\n", L->rcl_log_levels_add_logger_setting(&l, names[nm[i]], lv[i]));
      else if (op[i] == 4) rec("shrink %d\n", L->rcl_log_levels_shrink_to_size(&l));
      else {rec("copy %d\n", L->rcl_log_levels_copy(&l, &c)); rec_err(); rec_levels(L, &c);}
      rec_err();
    }
    rec_levels(L, &l); rec_err();
  END
  fail_at = -1;
}

static void security_case(void) {
  static const char * en[] = {NULL, "true", "True", ""}, * st[] = {NULL, "Enforce", "Permissive"}, * names[] = {"/", "/a", "/a/b", "/missing", "a", "/a/"};
  static char ks[300]; const char * dir = getenv("KS"); const char * kss[] = {NULL, "", dir, "/nonexistent"}, * ov[] = {NULL, "", "/a", "/missing", "/"};
  int e = rnd(4), s = rnd(3), k = rnd(4), o = rnd(5), n = rnd(6); (void)ks;
#define ENV(name, v) do {if (v) setenv(name, v, 1); else unsetenv(name);} while (0)
  if (rnd(3)) e = 1; if (rnd(3)) k = 2;
  ENV("ROS_SECURITY_ENABLE", en[e]); ENV("ROS_SECURITY_STRATEGY", st[s]); ENV("ROS_SECURITY_KEYSTORE", kss[k]); ENV("ROS_SECURITY_ENCLAVE_OVERRIDE", ov[o]);
  fail_at = rnd(3) == 0 ? (long)rnd(12) : -1;
  BOTH
    rmw_security_options_t so = {77, NULL};
    int r = L->rcl_get_security_options_from_environment(names[n], &A, &so); rec("%d %d %s\n", tally(r * 10 + !!so.security_root_path), so.enforce_security, S(so.security_root_path)); rec_err();
    A.deallocate(so.security_root_path, NULL);
    char * root = L->rcl_get_secure_root(names[n], &A); rec("%s\n", S(root)); rec_err(); A.deallocate(root, NULL);
  END
  fail_at = -1;
}

static void stage(const char * name) {printf("%-28s %10ld 件  差 %ld  既知 %ld\n", name, cases, diffs, known); for (int i = 0; i < 2000; i++) if (hist[i]) printf("   %d:%ld", i, hist[i]); puts(""); memset(hist, 0, sizeof hist); cases = diffs = known = 0; describe = text; fflush(stdout);}
int main(int argc, char ** argv) {
  load(&api[0], argv[1]); load(&api[1], argv[2]); rng = argc > 3 ? strtoull(argv[3], 0, 0) : 88172645463325252ull; scale = argc > 4 ? atol(argv[4]) : 1;
  for (int i = 0; i < 2; i++) {Dl_info d; dladdr((void *)api[i].rcl_lexer_analyze, &d); printf("%d: %s\n", i, d.dli_fname);}
  describe = text; (void)rcutils_logging_initialize(); rcutils_logging_set_output_handler(on_log);
  snprintf(okfile, sizeof okfile, "%s/ok.yaml", getenv("KS")); snprintf(badfile, sizeof badfile, "%s/bad.yaml", getenv("KS"));
  FILE * f = fopen(okfile, "w"); fputs("/**:\n  ros__parameters:\n    p: 2\n    q: [a, b]\nnode:\n  ros__parameters:\n    z: 1.5\n", f); fclose(f);
  f = fopen(badfile, "w"); fputs("a: [\n", f); fclose(f);
  enumerate("\\~/_.:*=nsodame1r", scale > 0 ? 5 : 3, lexer_case); stage("lexer 全列挙 長さ5まで");
  for (long i = 0; i < SC(4000000); i++) {pick(LEX, N(LEX), 5, 6); lexer_case();} stage("lexer 乱数");
  for (long i = 0; i < SC(300000); i++) {pick(LEX, N(LEX), 8, 10); lookahead_case();} stage("lexer_lookahead 操作列");
  enumerate("~/{}_a1 \x80", scale > 0 ? 5 : 3, validate_case); stage("topic_name 全列挙 長さ5まで");
  for (long i = 0; i < SC(500000); i++) {pick(NAMES, N(NAMES), 8, 8); validate_case();} stage("topic_name 乱数");
  for (long i = 0; i < SC(500000); i++) {
    static const char * E[] = {"/", "/", "foo", "a", "1", "_", " ", "/abcdefghijklmnopqrstuvwxyz", "/abcdefghijklmnopqrstuvwxyz0123456789", "/ab/cd/ef/gh/ij/kl/mn/op/qr"};
    pick(E, N(E), rnd(2) ? 6 : 24, 20); enclave_case();
  } for (long i = 0; i < 30000; i++) {
    int n = 240 + rnd(22); memset(text, 'a', n); text[0] = '/'; text[n] = 0; for (int k = 1 + rnd(9); k < n - 1; k += 9) text[k] = '/'; if (rnd(6) == 0) text[rnd(n)] = " /1"[rnd(3)];
    enclave_case();
  } stage("enclave_name 乱数");
  BOTH for (int v = -20; v < 1000; v++) {const char * s = L->rcl_topic_name_validation_result_string(v), * t = L->rcl_enclave_name_validation_result_string(v); rec("%s|%s\n", S(s), S(t));} END stage("検査結果の文字列");
  subs = rcutils_get_zero_initialized_string_map(); (void)rcutils_string_map_init(&subs, 0, rcutils_get_default_allocator());
  (void)rcutils_string_map_set(&subs, "x", "sub"); (void)rcutils_string_map_set(&subs, "yy", "/abs/yy");
  for (long i = 0; i < SC(400000); i++) {pick(NAMES, N(NAMES), 6, 40); if (rnd(300) == 0) {memset(text, 'a', 2100); text[2100] = 0;} expand_case();} stage("expand_topic_name");
  for (long i = 0; i < SC(100000); i++) levels_case(); stage("log_levels 操作列");
  for (long i = 0; i < SC(60000); i++) arguments_case(0); stage("arguments + remap");
  for (long i = 0; i < SC(60000); i++) arguments_case(1); stage("arguments 確保失敗");
  for (long i = 0; i < SC(40000); i++) security_case(); stage("security");
  return 0;
}
