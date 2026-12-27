// パラメータファイルの読み込み。実行時にファイルを作るので外部データは要らない。
// libs: -lrcl_yaml_param_parser -lrcutils
#include "common.h"

#include <rcl_yaml_param_parser/parser.h>
#include <rcutils/error_handling.h>

static void nodes(const char * path, int n_nodes, int n_params)
{
  FILE * f = fopen(path, "w");
  for (int n = 0; n < n_nodes; n++) {
    fprintf(f, "robot:\n  node_%d:\n    ros__parameters:\n", n);
    for (int p = 0; p < n_params; p += 10) {
      fprintf(f, "      plugin_group_%d:\n", p / 10);
      fprintf(f, "        enabled: true\n        rate: %d\n        gain: %d.25\n", p, p);
      fprintf(f, "        frame_id: \"base_link_%d\"\n        type: some_pkg::Plugin%d\n", p, p);
      fprintf(f, "        limits: [0.5, 1.5, %d.0]\n        names: [a, bb, ccc]\n", p);
      fprintf(f, "        depth: 10\n        use_sim_time: false\n        tolerance: 1.0e-3\n");
    }
  }
  fclose(f);
}

static void array(const char * path, int n, const char * format)
{
  FILE * f = fopen(path, "w");
  fprintf(f, "node:\n  ros__parameters:\n    table: [");
  for (int i = 0; i < n; i++) {fprintf(f, i ? ", " : ""); fprintf(f, format, i);}
  fprintf(f, "]\n");
  fclose(f);
}

static void parse(const char * path)
{
  rcl_params_t * params = rcl_yaml_node_struct_init(rcutils_get_default_allocator());
  if (!rcl_parse_yaml_file(path, params)) {
    fprintf(stderr, "%s: %s\n", path, rcutils_get_error_string().str);
    exit(1);
  }
  rcl_yaml_node_struct_fini(params);
}

int main(void)
{
  char dir[] = "/tmp/bench-yaml-XXXXXX";
  if (!mkdtemp(dir) || chdir(dir)) {return 1;}
  nodes("small.yaml", 1, 20);
  nodes("nav.yaml", 20, 50);
  nodes("wide.yaml", 1, 5000);
  array("doubles.yaml", 20000, "%d.5");
  array("strings.yaml", 20000, "name_%d");
  BENCH("yaml/1node_20params", parse("small.yaml"));
  BENCH("yaml/20nodes_50params", parse("nav.yaml"));
  BENCH("yaml/1node_5000params", parse("wide.yaml"));
  BENCH("yaml/double_array_20000", parse("doubles.yaml"));
  BENCH("yaml/string_array_20000", parse("strings.yaml"));
  rcl_params_t * params = rcl_yaml_node_struct_init(rcutils_get_default_allocator());
  rcl_parse_yaml_file("nav.yaml", params);
  BENCH("yaml/copy_20nodes", rcl_yaml_node_struct_fini(rcl_yaml_node_struct_copy(params)));
  BENCH(
    "yaml/override_value",
    rcl_parse_yaml_value("node_1", "plugin_group_1.rate", "42", params));
  return 0;
}
