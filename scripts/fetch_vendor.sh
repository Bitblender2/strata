#!/usr/bin/env bash
set -euo pipefail
export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL="*"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VENDOR="$ROOT/vendor"
ZED_REV="72bad71c4125e0d5ae84f03df91cb05f786501dd"

ZED_CRATES=(
  bench_metrics collections derive_refineable gpui gpui_apple gpui_ios gpui_linux
  gpui_macos gpui_macros gpui_platform gpui_shared_string gpui_util gpui_web gpui_wgpu
  gpui_windows http_client refineable scheduler sum_tree zlog ztracing ztracing_macro
)

shallow_fetch() {
  local dir="$1" url="$2" rev="$3"
  shift 3
  if [ -d "$dir/.git" ] && [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null)" = "$rev" ]; then
    echo "ok      $(basename "$dir") @ ${rev:0:8}"
    return
  fi
  echo "fetch   $(basename "$dir") @ ${rev:0:8}"
  mkdir -p "$dir"
  git -C "$dir" init -q
  git -C "$dir" config core.longpaths true
  git -C "$dir" remote remove origin 2>/dev/null || true
  git -C "$dir" remote add origin "$url"
  if [ "$#" -gt 0 ]; then
    git -C "$dir" fetch -q --depth 1 --filter=blob:none origin "$rev"
    git -C "$dir" sparse-checkout set --no-cone "$@"
  else
    git -C "$dir" fetch -q --depth 1 origin "$rev"
  fi
  git -C "$dir" checkout -q FETCH_HEAD
}

zed_paths=(/Cargo.toml /Cargo.lock)
for crate in "${ZED_CRATES[@]}"; do
  zed_paths+=("/crates/$crate/")
done
shallow_fetch "$VENDOR/zed" https://github.com/zed-industries/zed "$ZED_REV" "${zed_paths[@]}"

shallow_fetch "$VENDOR/git/async-task" https://github.com/smol-rs/async-task 41fd3359c75e221bd8b187a8ee361aa309c1714c
shallow_fetch "$VENDOR/git/font-kit" https://github.com/zed-industries/font-kit 94b0f28166665e8fd2f53ff6d268a14955c82269
shallow_fetch "$VENDOR/git/oo7" https://github.com/zed-industries/oo7 731c1215edb6905876c6137ab300428c7b8d7c13
shallow_fetch "$VENDOR/git/scap" https://github.com/zed-industries/scap b5c86ec58dd4b6b7732bf6ac8be03d6b1f190a82
shallow_fetch "$VENDOR/git/wasm_thread" https://github.com/zed-industries/wasm_thread 0cf96c7708dfb97ccf3da50347e25edcf75d6937
shallow_fetch "$VENDOR/git/xim" https://github.com/zed-industries/xim-rs.git 16f35a2c881b815a2b6cdfd6687988e84f8447d8
shallow_fetch "$VENDOR/git/wgpu" https://github.com/gfx-rs/wgpu cddb2f5d80dc0009b2ef6767635140cacf90a007 \
  '/*' '!/tests/' '!/examples/' '!/benches/' '!/cts_runner/' '!/player/' '!/naga/tests/' '!/docs/' '!/deno_webgpu/'

point_at_local() {
  local manifest="$1" url="$2" path="$3"
  sed -E "s#git = \"${url}\", rev = \"[0-9a-f]+\"#path = \"${path}\"#" "$manifest" > "$manifest.tmp"
  mv "$manifest.tmp" "$manifest"
}

ZED_ROOT="$VENDOR/zed/Cargo.toml"
point_at_local "$ZED_ROOT" https://github.com/zed-industries/font-kit ../git/font-kit
point_at_local "$ZED_ROOT" https://github.com/zed-industries/oo7 ../git/oo7/client
point_at_local "$ZED_ROOT" https://github.com/zed-industries/scap ../git/scap
point_at_local "$ZED_ROOT" https://github.com/zed-industries/wasm_thread ../git/wasm_thread
point_at_local "$ZED_ROOT" https://github.com/gfx-rs/wgpu ../git/wgpu/wgpu
point_at_local "$ZED_ROOT" https://github.com/smol-rs/async-task ../git/async-task
point_at_local "$VENDOR/zed/crates/gpui_linux/Cargo.toml" https://github.com/zed-industries/xim-rs.git ../../../git/xim
point_at_local "$VENDOR/zed/crates/gpui_wgpu/Cargo.toml" https://github.com/gfx-rs/wgpu ../../../git/wgpu/naga

echo "vendor ready"
