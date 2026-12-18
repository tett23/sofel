#!/bin/sh
# Count test skips across the repository and CI workflows (ADR 0259).
# Usage: scripts/ci/count-test-skips.sh [--root DIR]
#        scripts/ci/count-test-skips.sh --help
set -eu
LC_ALL=C
export LC_ALL

usage() {
  cat <<'EOF'
Usage: scripts/ci/count-test-skips.sh [--root DIR]
       scripts/ci/count-test-skips.sh --help

Count test skips across the repository and CI workflows:
  1. #[ignore] tests not executed with --ignored in CI
  2. Unenforced conditional skips (missing SOFEL_REQUIRE_* guard or CI enforcement)
  3. --skip flags passed to cargo test or test binaries in CI/test scripts

Prints detail lines to stderr and the total integer count on the last line of stdout.
Exits 0 whenever measurement succeeds (including non-zero skip counts), and non-zero on usage or I/O errors.
EOF
}

die() {
  printf 'count-test-skips.sh: %s\n' "$1" >&2
  exit 1
}

root=
while [ $# -gt 0 ]; do
  case "$1" in
    --help|-h)
      usage
      exit 0
      ;;
    --root)
      [ $# -ge 2 ] || die "--root requires a directory argument"
      [ -z "$root" ] || die "--root specified more than once"
      root=$2
      shift
      ;;
    --root=*)
      [ -z "$root" ] || die "--root specified more than once"
      root=${1#--root=}
      [ -n "$root" ] || die "--root requires a directory argument"
      ;;
    -*)
      die "unknown option: $1"
      ;;
    *)
      die "unexpected argument: $1"
      ;;
  esac
  shift
done

if [ -z "$root" ]; then
  root=$(cd "$(dirname "$0")/../.." && pwd)
fi

[ -d "$root" ] || die "root directory does not exist: $root"
root=$(cd "$root" && pwd -P)

if [ ! -d "$root/crates" ] && [ ! -d "$root/tools" ] && [ ! -d "$root/fuzz" ] && \
   [ ! -d "$root/bench" ] && [ ! -d "$root/scripts/tests" ] && [ ! -d "$root/.github/workflows" ]; then
  die "target tree missing under: $root"
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-skip-count.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

# 1. Discover packages and workspace default/all members.
: >"$tmp/pkgs.tsv"
for manifest in "$root"/crates/*/Cargo.toml "$root"/tools/*/Cargo.toml "$root"/fuzz/Cargo.toml "$root"/bench/Cargo.toml; do
  [ -f "$manifest" ] || continue
  pkg_dir=${manifest%/Cargo.toml}
  rel_dir=${pkg_dir#"$root"/}
  pkg_name=$(awk '
    /^\[/ { in_pkg = ($0 ~ /^\[package\][[:space:]]*$/) }
    in_pkg && /^[[:space:]]*name[[:space:]]*=/ {
      val = $0
      sub(/^[^=]*=[[:space:]]*"/, "", val)
      sub(/".*$/, "", val)
      print val
      exit
    }
  ' "$manifest")
  if [ -n "$pkg_name" ]; then
    printf '%s\t%s\n' "$rel_dir" "$pkg_name" >>"$tmp/pkgs.tsv"
  fi
done
# Fallback for fixture roots without Cargo.toml.
: >"$tmp/dirs.list"
for dir in "$root"/crates/* "$root"/tools/* "$root"/fuzz "$root"/bench; do
  [ -d "$dir" ] || continue
  rel_dir=${dir#"$root"/}
  case "$rel_dir" in */target) continue ;; esac
  printf '%s\n' "$rel_dir" >>"$tmp/dirs.list"
done
awk -F '\t' '
  NR == FNR { seen[$1] = 1; print; next }
  !($1 in seen) {
    name = $1
    sub(/^.*\//, "", name)
    print $1 "\t" name
  }
' "$tmp/pkgs.tsv" "$tmp/dirs.list" >"$tmp/pkgs.tsv.new"
mv "$tmp/pkgs.tsv.new" "$tmp/pkgs.tsv"

: >"$tmp/ws_members.txt"
: >"$tmp/ws_default.txt"
if [ -f "$root/Cargo.toml" ]; then
  awk -F '\t' -v root_toml="$root/Cargo.toml" -v mem_out="$tmp/ws_members.txt" -v def_out="$tmp/ws_default.txt" '
    BEGIN {
      while ((getline line < root_toml) > 0) {
        if (line ~ /^members[[:space:]]*=/) sec = "members"
        else if (line ~ /^default-members[[:space:]]*=/) sec = "default"
        else if (line ~ /^exclude[[:space:]]*=/) sec = "exclude"
        else if (line ~ /^\[/) sec = ""
        if (sec != "") {
          rest = line
          while (match(rest, /"[^"]+"/)) {
            item = substr(rest, RSTART + 1, RLENGTH - 2)
            if (sec == "members") members[item] = 1
            else if (sec == "default") defaults[item] = 1
            else if (sec == "exclude") excludes[item] = 1
            rest = substr(rest, RSTART + RLENGTH)
          }
          if (line ~ /\]/) sec = ""
        }
      }
      close(root_toml)
    }
    {
      dir = $1; pkg = $2
      if ((dir in members) && !(dir in excludes)) print pkg > mem_out
      if ((dir in defaults) && !(dir in excludes)) print pkg > def_out
    }
  ' "$tmp/pkgs.tsv"
fi
# If no workspace Cargo.toml or empty members, treat crates/* as workspace members/default.
if [ ! -s "$tmp/ws_members.txt" ]; then
  awk -F '\t' '$1 ~ /^crates\// { print $2 }' "$tmp/pkgs.tsv" >"$tmp/ws_members.txt"
fi
if [ ! -s "$tmp/ws_default.txt" ]; then
  cp "$tmp/ws_members.txt" "$tmp/ws_default.txt"
fi

# 2. Extract commands and environment from .github/workflows/*.yml and referenced scripts/*.sh.
: >"$tmp/workflows.list"
if [ -d "$root/.github/workflows" ]; then
  for yf in "$root"/.github/workflows/*.yml "$root"/.github/workflows/*.yaml; do
    [ -f "$yf" ] && printf '%s\n' "$yf" >>"$tmp/workflows.list"
  done
fi

: >"$tmp/ci_raw_cmds.tsv"
if [ -s "$tmp/workflows.list" ]; then
  awk -v root="$root" '
    function trim(s) { sub(/^[[:space:]]+/, "", s); sub(/[[:space:]]+$/, "", s); return s }
    function unquote(s) {
      s = trim(s)
      if ((substr(s, 1, 1) == "\047" && substr(s, length(s), 1) == "\047") ||
          (substr(s, 1, 1) == "\"" && substr(s, length(s), 1) == "\"")) {
        s = substr(s, 2, length(s) - 2)
      }
      return s
    }
    function indent_of(s,    n) {
      match(s, /^[ ]*/)
      return RLENGTH
    }
    function join_env(arr,    k, out) {
      out = ""
      for (k in arr) {
        if (arr[k] != "") out = (out == "" ? "" : out ",") k "=" arr[k]
      }
      return out
    }
    function emit_script(loc, env_str, script_text,    n, i, line, buf, joined) {
      n = split(script_text, lines, "\n")
      buf = ""
      for (i = 1; i <= n; i++) {
        line = lines[i]
        # Strip shell comments outside quotes (approximate: leading # or space #)
        if (line ~ /^[[:space:]]*#/) continue
        sub(/[[:space:]]+#[^"\047]*$/, "", line)
        if (line ~ /\\[[:space:]]*$/) {
          sub(/\\[[:space:]]*$/, "", line)
          buf = buf " " trim(line)
          continue
        }
        joined = trim(buf " " line)
        buf = ""
        if (joined != "") {
          printf "%s\t%s\t%s\n", loc, env_str, joined
        }
      }
      if (buf != "") printf "%s\t%s\t%s\n", loc, env_str, trim(buf)
    }
    function flush_run(    e, k) {
      if (!in_run) return
      delete combined
      for (k in wf_env) combined[k] = wf_env[k]
      for (k in job_env) combined[k] = job_env[k]
      for (k in step_env) combined[k] = step_env[k]
      e = join_env(combined)
      emit_script(run_loc, e, run_buf)
      in_run = 0
      run_buf = ""
    }
    BEGIN {
      list_file = ARGV[1]
      ARGV[1] = ""
      ARGC = 1
      while ((getline wf < list_file) > 0) {
        rel = wf
        if (substr(rel, 1, length(root) + 1) == root "/") rel = substr(rel, length(root) + 2)
        delete wf_env
        delete job_env
        delete step_env
        in_top_env = 0; in_jobs = 0; in_job_env = 0; in_steps = 0; in_step_env = 0; in_run = 0
        top_env_ind = -1; job_ind = -1; job_env_ind = -1; step_ind = -1; step_env_ind = -1; run_ind = -1
        ln = 0
        while ((getline line < wf) > 0) {
          ln++
          if (in_run) {
            if (line ~ /^[[:space:]]*$/) {
              run_buf = run_buf "\n"
              continue
            }
            ind = indent_of(line)
            if (ind > run_ind) {
              run_buf = (run_buf == "" ? "" : run_buf "\n") substr(line, run_ind + 1)
              continue
            } else {
              flush_run()
            }
          }
          if (line ~ /^[[:space:]]*#/ || line ~ /^[[:space:]]*$/) continue
          ind = indent_of(line)
          content = substr(line, ind + 1)
          if (ind == 0) {
            in_top_env = 0; in_jobs = 0; in_job_env = 0; in_steps = 0; in_step_env = 0
            if (content ~ /^env:[[:space:]]*$/) { in_top_env = 1; top_env_ind = 0 }
            else if (content ~ /^jobs:[[:space:]]*$/) { in_jobs = 1 }
            continue
          }
          if (in_top_env && ind > top_env_ind) {
            if (match(content, /^[A-Za-z0-9_]+:[[:space:]]*/)) {
              k = substr(content, 1, RLENGTH); sub(/:.*$/, "", k)
              v = unquote(substr(content, RLENGTH + 1))
              wf_env[k] = v
            }
            continue
          } else if (in_top_env && ind <= top_env_ind) {
            in_top_env = 0
          }
          if (!in_jobs) continue
          if (ind == 2 && content ~ /^[A-Za-z0-9_-]+:[[:space:]]*$/) {
            delete job_env; delete step_env
            in_job_env = 0; in_steps = 0; in_step_env = 0
            job_ind = 2
            continue
          }
          if (in_job_env && ind > job_env_ind) {
            if (match(content, /^[A-Za-z0-9_]+:[[:space:]]*/)) {
              k = substr(content, 1, RLENGTH); sub(/:.*$/, "", k)
              v = unquote(substr(content, RLENGTH + 1))
              job_env[k] = v
            }
            continue
          } else if (in_job_env && ind <= job_env_ind) {
            in_job_env = 0
          }
          if (ind == 4) {
            if (content ~ /^env:[[:space:]]*$/) { in_job_env = 1; job_env_ind = 4; continue }
            if (content ~ /^steps:[[:space:]]*$/) { in_steps = 1; step_ind = -1; continue }
          }
          if (!in_steps) continue
          if (content ~ /^-[[:space:]]+/) {
            delete step_env
            in_step_env = 0
            step_ind = ind
            sub(/^-[[:space:]]+/, "", content)
            ind = ind + 2
          } else if (step_ind >= 0 && ind <= step_ind) {
            in_steps = 0
            in_step_env = 0
            continue
          }
          if (in_step_env && ind > step_env_ind) {
            if (match(content, /^[A-Za-z0-9_]+:[[:space:]]*/)) {
              k = substr(content, 1, RLENGTH); sub(/:.*$/, "", k)
              v = unquote(substr(content, RLENGTH + 1))
              step_env[k] = v
            }
            continue
          } else if (in_step_env && ind <= step_env_ind) {
            in_step_env = 0
          }
          if (content ~ /^env:[[:space:]]*$/) {
            in_step_env = 1; step_env_ind = ind
            continue
          }
          if (content ~ /^run:[[:space:]]*[|>][-+]?[[:space:]]*$/) {
            in_run = 1
            run_ind = (step_ind >= 0 && ind == step_ind + 2) ? step_ind + 2 : ind
            run_loc = rel ":" ln
            run_buf = ""
            continue
          }
          if (match(content, /^run:[[:space:]]*/)) {
            cmd = trim(substr(content, RLENGTH + 1))
            delete combined
            for (k in wf_env) combined[k] = wf_env[k]
            for (k in job_env) combined[k] = job_env[k]
            for (k in step_env) combined[k] = step_env[k]
            emit_script(rel ":" ln, join_env(combined), cmd)
            continue
          }
        }
        flush_run()
        close(wf)
      }
      close(list_file)
    }
  ' "$tmp/workflows.list" >"$tmp/ci_raw_cmds.tsv"
fi

# Also scan scripts/run-tests.sh, scripts/test-*.sh, scripts/render-font-gallery.sh for --skip
# and resolve referenced scripts/*.sh from ci_raw_cmds.tsv.
: >"$tmp/ci_cmds.tsv"
: >"$tmp/skip_flags.tsv"

awk -F '\t' -v root="$root" -v pkgs_file="$tmp/pkgs.tsv" -v ws_mem_file="$tmp/ws_members.txt" -v ws_def_file="$tmp/ws_default.txt" -v cmds_out="$tmp/ci_cmds.tsv" -v skips_out="$tmp/skip_flags.tsv" '
  function trim(s) { sub(/^[[:space:]]+/, "", s); sub(/[[:space:]]+$/, "", s); return s }
  function load_pkgs(    line, a) {
    while ((getline line < pkgs_file) > 0) {
      split(line, a, "\t")
      dir_to_pkg[a[1]] = a[2]
      pkg_known[a[2]] = 1
    }
    close(pkgs_file)
    while ((getline line < ws_mem_file) > 0) {
      ws_members[line] = 1
    }
    close(ws_mem_file)
    while ((getline line < ws_def_file) > 0) {
      ws_defaults[line] = 1
    }
    close(ws_def_file)
  }
  function tokenize(cmd, toks,    i, c, q, tok, n) {
    n = 0; tok = ""; q = ""
    for (i = 1; i <= length(cmd); i++) {
      c = substr(cmd, i, 1)
      if (q != "") {
        if (c == q) q = ""
        else if (c == "\\" && q == "\"" && i < length(cmd)) {
          i++
          tok = tok substr(cmd, i, 1)
        } else {
          tok = tok c
        }
      } else {
        if (c == "\"" || c == "\047") q = c
        else if (c ~ /[[:space:]]/) {
          if (tok != "") { toks[++n] = tok; tok = "" }
        } else if (c == ";" || c == "|" || c == "&") {
          if (tok != "") { toks[++n] = tok; tok = "" }
          if ((c == "|" || c == "&") && substr(cmd, i + 1, 1) == c) {
            toks[++n] = c c; i++
          } else {
            toks[++n] = c
          }
        } else {
          tok = tok c
        }
      }
    }
    if (tok != "") toks[++n] = tok
    return n
  }
  function merge_env_str(dst, env_str,    n, i, kv, eq) {
    if (env_str == "") return
    n = split(env_str, kv, ",")
    for (i = 1; i <= n; i++) {
      eq = index(kv[i], "=")
      if (eq > 1) dst[substr(kv[i], 1, eq - 1)] = substr(kv[i], eq + 1)
    }
  }
  function env_list(arr,    k, out) {
    out = ""
    for (k in arr) {
      if (k ~ /^SOFEL_REQUIRE_/ && arr[k] == "1") {
        out = (out == "" ? "" : out ",") k
      }
    }
    return out
  }
  function parse_cargo_test(loc, cur_env, toks, start, end,    i, t, after_sep, has_ignored, has_exact, is_ws, pkgs, excl, targets, filters, pcnt, tcnt, fcnt, mp, pdir, p, next_val) {
    after_sep = 0; has_ignored = 0; has_exact = 0; is_ws = 0
    delete pkgs; delete excl; delete targets; delete filters
    pcnt = 0; tcnt = 0; fcnt = 0
    for (i = start; i <= end; i++) {
      t = toks[i]
      if (t == "--") { after_sep = 1; continue }
      if (!after_sep) {
        if (t == "-p" || t == "--package") {
          if (i + 1 <= end) { pkgs[++pcnt] = toks[++i] }
        } else if (t ~ /^--package=/) {
          pkgs[++pcnt] = substr(t, 11)
        } else if (t == "--manifest-path") {
          if (i + 1 <= end) {
            mp = toks[++i]
            sub(/^\.\//, "", mp)
            sub(/\/?Cargo\.toml$/, "", mp)
            if (mp in dir_to_pkg) pkgs[++pcnt] = dir_to_pkg[mp]
          }
        } else if (t ~ /^--manifest-path=/) {
          mp = substr(t, 17)
          sub(/^\.\//, "", mp)
          sub(/\/?Cargo\.toml$/, "", mp)
          if (mp in dir_to_pkg) pkgs[++pcnt] = dir_to_pkg[mp]
        } else if (t == "--workspace" || t == "--all") {
          is_ws = 1
        } else if (t == "--exclude") {
          if (i + 1 <= end) excl[toks[++i]] = 1
        } else if (t ~ /^--exclude=/) {
          excl[substr(t, 11)] = 1
        } else if (t == "--test") {
          if (i + 1 <= end) targets[++tcnt] = toks[++i]
        } else if (t ~ /^--test=/) {
          targets[++tcnt] = substr(t, 8)
        } else if (t == "--lib") {
          targets[++tcnt] = "__lib__"
        } else if (t == "--doc") {
          targets[++tcnt] = "__doc__"
        } else if (t == "--ignored" || t == "--include-ignored") {
          has_ignored = 1
        } else if (t == "--skip" || t ~ /^--skip=/) {
          printf "skip-flag\t%s\t%s\n", loc, "cargo test " t > skips_out
          if (t == "--skip" && i + 1 <= end) i++
        } else if (t == "--bin" || t == "--example" || t == "--bench" || t == "--target" || t == "--features" || t == "-F" || t == "--jobs" || t == "-j" || t == "--color" || t == "--message-format" || t == "--target-dir" || t == "--profile") {
          if (i + 1 <= end) i++
        } else if (t ~ /^-/) {
          # other cargo flags
        } else {
          filters[++fcnt] = t
        }
      } else {
        if (t == "--ignored" || t == "--include-ignored") {
          has_ignored = 1
        } else if (t == "--exact") {
          has_exact = 1
        } else if (t == "--skip" || t ~ /^--skip=/) {
          printf "skip-flag\t%s\t%s\n", loc, "cargo test " t > skips_out
          if (t == "--skip" && i + 1 <= end) i++
        } else if (t == "--test-threads" || t == "--format" || t == "--logfile" || t == "-Z") {
          if (i + 1 <= end) i++
        } else if (t ~ /^-/) {
          # other test binary flags
        } else {
          filters[++fcnt] = t
        }
      }
    }
    pkg_str = ""
    if (pcnt > 0) {
      for (i = 1; i <= pcnt; i++) pkg_str = (pkg_str == "" ? "" : pkg_str ",") pkgs[i]
    } else if (is_ws) {
      for (p in ws_members) {
        if (!(p in excl)) pkg_str = (pkg_str == "" ? "" : pkg_str ",") p
      }
    } else {
      for (p in ws_defaults) {
        if (!(p in excl)) pkg_str = (pkg_str == "" ? "" : pkg_str ",") p
      }
    }
    tgt_str = ""
    for (i = 1; i <= tcnt; i++) tgt_str = (tgt_str == "" ? "" : tgt_str ",") targets[i]
    if (tgt_str == "") tgt_str = "*"
    flt_str = ""
    for (i = 1; i <= fcnt; i++) flt_str = (flt_str == "" ? "" : flt_str ",") filters[i]
    printf "cargo_test\t%s\t%s\t%d\t%s\t%s\t%d\t%s\n", loc, env_list(cur_env), has_ignored, pkg_str, tgt_str, has_exact, flt_str > cmds_out
  }
  function process_line(loc, base_env, line, is_script_ctx,    toks, n, s, e, i, k, v, eq, cur_env, cmd_head, sc_path, has_runner_req) {
    n = tokenize(line, toks)
    if (n == 0) return
    s = 1
    while (s <= n) {
      e = s
      while (e <= n && toks[e] != ";" && toks[e] != "&&" && toks[e] != "||" && toks[e] != "|") e++
      if (s <= e - 1) {
        delete cur_env
        for (k in base_env) cur_env[k] = base_env[k]
        i = s
        # Skip shell control words
        while (i <= e - 1 && (toks[i] == "if" || toks[i] == "then" || toks[i] == "else" || toks[i] == "elif" || toks[i] == "do" || toks[i] == "!")) i++
        if (i <= e - 1 && toks[i] == "export") {
          i++
          while (i <= e - 1) {
            eq = index(toks[i], "=")
            if (eq > 1) {
              k = substr(toks[i], 1, eq - 1)
              v = substr(toks[i], eq + 1)
              base_env[k] = v
              cur_env[k] = v
              # Capture SOFEL_REQUIRE_* inside CARGO_TARGET_WASM32_WASIP1_RUNNER
              if (k == "CARGO_TARGET_WASM32_WASIP1_RUNNER" && match(v, /SOFEL_REQUIRE_[A-Z0-9_]+=1/)) {
                rk = substr(v, RSTART, RLENGTH - 2)
                base_env[rk] = "1"
                cur_env[rk] = "1"
              }
            }
            i++
          }
          s = e + 1; continue
        }
        while (i <= e - 1 && toks[i] ~ /^[A-Za-z_][A-Za-z0-9_]*=/) {
          eq = index(toks[i], "=")
          k = substr(toks[i], 1, eq - 1)
          v = substr(toks[i], eq + 1)
          cur_env[k] = v
          i++
        }
        if (i <= e - 1) {
          # Detect cargo test (including via wrapper like measure-process-tree.sh)
          found_cargo = 0
          for (j = i; j < e - 1; j++) {
            if (toks[j] == "cargo" && toks[j + 1] == "test") {
              parse_cargo_test(loc, cur_env, toks, j + 2, e - 1)
              found_cargo = 1
              break
            }
          }
          if (!found_cargo) {
            # Check --skip passed to test binaries in workflow/test scripts
            for (j = i; j <= e - 1; j++) {
              if ((toks[j] == "--skip" || toks[j] ~ /^--skip=/) &&
                  (toks[i] ~ /(^|\/)(test|wasmtime|sh|bash|xargs)/ || toks[i] ~ /^\$/) &&
                  toks[i] != "grep" && toks[i] != "rg" && toks[i] != "awk" && toks[i] != "sed") {
                printf "skip-flag\t%s\t%s\n", loc, toks[i] " " toks[j] > skips_out
              }
            }
            # Check script invocation: scripts/...
            for (j = i; j <= e - 1; j++) {
              if (toks[j] ~ /(^|\/)scripts\/[^[:space:]]+\.sh$/) {
                sc_path = toks[j]
                sub(/^.*\//, "", sc_path)
                if (toks[j] ~ /scripts\/tests\//) {
                  sc_rel = "scripts/tests/" sc_path
                  printf "script_run\t%s\t%s\t%s\n", loc, env_list(cur_env), sc_rel > cmds_out
                } else {
                  sc_rel = "scripts/" sc_path
                  sc_mode = (j + 1 <= e - 1 && toks[j + 1] !~ /^-/) ? toks[j + 1] : ""
                  printf "script_run\t%s\t%s\t%s\t%s\n", loc, env_list(cur_env), sc_rel, sc_mode > cmds_out
                  enqueue_script(sc_rel, env_list(cur_env))
                }
              }
            }
          }
        }
      }
      s = e + 1
    }
  }
  function enqueue_script(rel, env_str,    full, ln, line, buf, joined, b_env) {
    if ((rel SUBSEP env_str) in visited_script) return
    visited_script[rel, env_str] = 1
    full = root "/" rel
    if ((getline test_line < full) < 0) return
    close(full)
    delete b_env
    merge_env_str(b_env, env_str)
    ln = 0; buf = ""
    while ((getline line < full) > 0) {
      ln++
      if (line ~ /^[[:space:]]*#/) continue
      sub(/[[:space:]]+#[^"\047]*$/, "", line)
      if (line ~ /\\[[:space:]]*$/) {
        sub(/\\[[:space:]]*$/, "", line)
        buf = buf " " trim(line)
        continue
      }
      joined = trim(buf " " line)
      buf = ""
      if (joined != "") process_line(rel ":" ln, b_env, joined, 1)
    }
    if (buf != "") process_line(rel ":" ln, b_env, trim(buf), 1)
    close(full)
  }
  BEGIN {
    load_pkgs()
    raw_file = ARGV[1]
    ARGV[1] = ""
    ARGC = 1
    prev_loc = ""
    while ((getline row < raw_file) > 0) {
      split(row, f, "\t")
      loc = f[1]; env_str = f[2]; cmd = f[3]
      # Reset step env when moving to a new run block
      split(loc, lp, ":")
      if (loc != prev_loc) {
        delete step_b_env
        merge_env_str(step_b_env, env_str)
        prev_loc = loc
      }
      process_line(loc, step_b_env, cmd, 0)
    }
    close(raw_file)
  }
' "$tmp/ci_raw_cmds.tsv"

# Also scan standalone test-execution scripts for --skip flags if not already scanned via workflows.
for sfile in "$root"/scripts/run-tests.sh "$root"/scripts/test-*.sh "$root"/scripts/render-font-gallery.sh; do
  [ -f "$sfile" ] || continue
  rel=${sfile#"$root"/}
  awk -v rel="$rel" -v skips_out="$tmp/skip_flags.tsv" '
    /^[[:space:]]*#/ { next }
    {
      line = $0
      sub(/[[:space:]]+#.*$/, "", line)
      if (line ~ /(cargo[[:space:]]+test|wasmtime|"\$exe"|"\$1")[[:space:]].*[[:space:]]--skip([[:space:]=]|$)/) {
        printf "skip-flag\t%s:%d\t%s\n", rel, NR, rel >> skips_out
      }
    }
  ' "$sfile"
done
sort -u "$tmp/skip_flags.tsv" >"$tmp/skip_flags_uniq.tsv"

# 3. Collect all .rs files under crates/, tools/, fuzz/, bench/ (excluding target/).
: >"$tmp/rs_files.list"
for sub in crates tools fuzz bench; do
  if [ -d "$root/$sub" ]; then
    find "$root/$sub" -type d -name target -prune -o -type f -name '*.rs' -print
  fi
done | LC_ALL=C sort >"$tmp/rs_files.list"

# 3b. Collect C and shell test files for 2a/2b.
: >"$tmp/c_files.list"
if [ -d "$root/crates/sofel-capi/tests/c" ]; then
  find "$root/crates/sofel-capi/tests/c" -type f -name '*.c' -print | LC_ALL=C sort >"$tmp/c_files.list"
fi
: >"$tmp/sh_test_files.list"
if [ -d "$root/scripts/tests" ]; then
  find "$root/scripts/tests" -type f -name 'test-*.sh' -print | LC_ALL=C sort >"$tmp/sh_test_files.list"
fi

# 4. Run main static analyzer across Rust, C, and shell test files.
awk -v root="$root" \
    -v pkgs_file="$tmp/pkgs.tsv" \
    -v cmds_file="$tmp/ci_cmds.tsv" \
    -v skips_file="$tmp/skip_flags_uniq.tsv" \
    -v rs_list="$tmp/rs_files.list" \
    -v c_list="$tmp/c_files.list" \
    -v sh_list="$tmp/sh_test_files.list" '
  function trim(s) { sub(/^[[:space:]]+/, "", s); sub(/[[:space:]]+$/, "", s); return s }
  function dirname_of(p,    d) {
    d = p
    if (d ~ /\//) { sub(/\/[^\/]+$/, "", d); return d }
    return ""
  }
  function resolve_pkg(rel,    best_d, best_p, d) {
    best_d = ""
    best_p = ""
    for (d in dir_to_pkg) {
      if (substr(rel, 1, length(d) + 1) == d "/" && length(d) > length(best_d)) {
        best_d = d
        best_p = dir_to_pkg[d]
      }
    }
    return best_p
  }
  function strip_comments_and_strings(line,    out, rest, pos, end_pat, tok, bs, k, hashes) {
    if (!rs_in_block_comment && !rs_in_raw_str && !rs_in_str) {
      if (index(line, "//") == 0 && index(line, "/*") == 0 && index(line, "\"") == 0) {
        return line
      }
      if (line ~ /^[[:space:]]*\/\//) {
        return ""
      }
    } else if (rs_in_block_comment && index(line, "*/") == 0) {
      return ""
    } else if (rs_in_raw_str && index(line, "\"") == 0) {
      return ""
    } else if (rs_in_str && index(line, "\"") == 0) {
      return ""
    }
    rest = line
    if (!rs_in_block_comment && !rs_in_raw_str && !rs_in_str && index(rest, "\047") > 0) {
      gsub(/b?\047"\047/, " ", rest)
    }
    out = ""
    while (rest != "") {
      if (rs_in_block_comment) {
        pos = index(rest, "*/")
        if (pos == 0) return out
        rest = substr(rest, pos + 2)
        rs_in_block_comment = 0
        continue
      }
      if (rs_in_raw_str) {
        end_pat = "\"" rs_raw_end
        pos = index(rest, end_pat)
        if (pos == 0) return out
        rest = substr(rest, pos + length(end_pat))
        rs_in_raw_str = 0
        out = out "\"\""
        continue
      }
      if (rs_in_str) {
        pos = index(rest, "\"")
        if (pos == 0) return out
        bs = 0
        k = pos - 1
        while (k >= 1 && substr(rest, k, 1) == "\\") { bs++; k-- }
        rest = substr(rest, pos + 1)
        if (bs % 2 == 0) {
          rs_in_str = 0
          out = out "\"\""
        }
        continue
      }
      if (!match(rest, /\/\/|\/\*|"/)) {
        out = out rest
        break
      }
      tok = substr(rest, RSTART, RLENGTH)
      if (tok == "//") {
        out = out substr(rest, 1, RSTART - 1)
        break
      } else if (tok == "/*") {
        out = out substr(rest, 1, RSTART - 1)
        rest = substr(rest, RSTART + 2)
        rs_in_block_comment = 1
      } else {
        # Check for r#"..."# or br#"..."# immediately before double-quote
        k = RSTART - 1
        hashes = ""
        while (k >= 1 && substr(rest, k, 1) == "#") {
          hashes = hashes "#"
          k--
        }
        if (hashes != "" && k >= 1 && substr(rest, k, 1) == "r") {
          if (k == 1 || substr(rest, k - 1, 1) !~ /[A-Za-z0-9_]/) {
            out = out substr(rest, 1, k - 1)
            rs_raw_end = hashes
            rest = substr(rest, RSTART + 1)
            rs_in_raw_str = 1
            continue
          }
          if (k >= 2 && substr(rest, k - 1, 1) == "b" && (k == 2 || substr(rest, k - 2, 1) !~ /[A-Za-z0-9_]/)) {
            out = out substr(rest, 1, k - 2)
            rs_raw_end = hashes
            rest = substr(rest, RSTART + 1)
            rs_in_raw_str = 1
            continue
          }
        }
        out = out substr(rest, 1, RSTART - 1)
        rest = substr(rest, RSTART + 1)
        rs_in_str = 1
      }
    }
    return out
  }
  function count_braces(s,    tmp, opens, closes) {
    if (index(s, "{") == 0 && index(s, "}") == 0) return 0
    tmp = s
    opens = gsub(/\{/, "{", tmp)
    closes = gsub(/\}/, "}", tmp)
    return opens - closes
  }
  function check_ignored_in_ci(pkg, tgt, fn_name,    i, n, p_arr, t_arr, f_arr, j, p_ok, t_ok, f_ok) {
    for (i = 1; i <= ci_cargo_n; i++) {
      if (ci_ignored[i] != 1) continue
      p_ok = 0
      n = split(ci_pkgs[i], p_arr, ",")
      for (j = 1; j <= n; j++) if (p_arr[j] == pkg) { p_ok = 1; break }
      if (!p_ok) continue
      t_ok = 0
      if (ci_tgts[i] == "*") {
        t_ok = 1
      } else {
        n = split(ci_tgts[i], t_arr, ",")
        for (j = 1; j <= n; j++) {
          if (tgt != "" && t_arr[j] == tgt) { t_ok = 1; break }
          if (tgt == "" && t_arr[j] == "__lib__") { t_ok = 1; break }
        }
      }
      if (!t_ok) continue
      if (ci_filters[i] == "") return 1
      n = split(ci_filters[i], f_arr, ",")
      for (j = 1; j <= n; j++) {
        if (ci_exact[i]) {
          if (fn_name == f_arr[j]) return 1
        } else {
          if (index(fn_name, f_arr[j]) > 0) return 1
        }
      }
    }
    return 0
  }
  function record_issue(kind, loc, id) {
    printf "%s\t%s\t%s\n", kind, loc, id > "/dev/stderr"
    total_skips++
  }
  function check_2b_rust(pkg, tgt, req_var,    i, n, p_arr, t_arr, j, p_ok, t_ok, e_arr) {
    for (i = 1; i <= ci_cargo_n; i++) {
      p_ok = 0
      n = split(ci_pkgs[i], p_arr, ",")
      for (j = 1; j <= n; j++) if (p_arr[j] == pkg) { p_ok = 1; break }
      if (!p_ok) continue
      t_ok = 0
      if (ci_tgts[i] == "*") {
        t_ok = 1
      } else {
        n = split(ci_tgts[i], t_arr, ",")
        for (j = 1; j <= n; j++) {
          if (tgt != "" && t_arr[j] == tgt) { t_ok = 1; break }
          if (tgt == "" && t_arr[j] == "__lib__") { t_ok = 1; break }
        }
      }
      if (!t_ok) continue
      n = split(ci_envs[i], e_arr, ",")
      for (j = 1; j <= n; j++) if (e_arr[j] == req_var) return 1
    }
    return 0
  }
  function check_2b_script(sc_rel, req_var,    i, n, e_arr, j, found_any, has_td, has_req, m, mode_has_td, mode_has_req) {
    found_any = 0
    delete mode_has_td
    delete mode_has_req
    for (i = 1; i <= ci_script_n; i++) {
      if (ci_sc_path[i] == sc_rel) {
        m = ci_sc_mode[i]
        n = split(ci_sc_envs[i], e_arr, ",")
        has_req = 0; has_td = 0
        for (j = 1; j <= n; j++) {
          if (e_arr[j] == req_var) has_req = 1
          if (e_arr[j] == "SOFEL_REQUIRE_TESTDATA") has_td = 1
        }
        if (has_req) {
          found_any = 1
          mode_has_req[m] = 1
        }
        if (has_td) mode_has_td[m] = 1
      }
    }
    if (sc_rel == "scripts/test-capi.sh") {
      for (m in mode_has_td) {
        if (!mode_has_req[m]) return 0
      }
    }
    return found_any
  }
  function analyze_rust_fn(rel, pkg, fn_name, fn_start_line, fn_len,    i, l, has_testdata, has_extra, has_ft_dump, has_ft_brotli, has_ft_png, has_hb_dump, has_ps_corpus, has_ghc_wasm, has_debug_cfg, has_dir_walk, req_td, req_ef, req_hb, req_ft, req_gw, has_skip_branch, skip_line, l_clean, res_ctx, any_res) {
    if (fn_name ~ /_skips_/) return
    any_res = 0
    for (i = 1; i <= fn_len; i++) {
      l = fn_lines[i]
      if (index(l, "SOFEL_") > 0 || index(l, "target/testdata") > 0 || index(l, "extra-fonts") > 0 || index(l, "paths::") > 0 || index(l, "debug_assertions") > 0) {
        any_res = 1
        break
      }
    }
    if (!any_res) return
    has_testdata = 0; has_extra = 0; has_ft_dump = 0; has_ft_brotli = 0; has_ft_png = 0
    has_hb_dump = 0; has_ps_corpus = 0; has_ghc_wasm = 0; has_debug_cfg = 0
    has_dir_walk = 0
    req_td = 0; req_ef = 0; req_hb = 0; req_ft = 0; req_gw = 0
    # Pass 1: check required guards and resource mentions in this function.
    for (i = 1; i <= fn_len; i++) {
      l = fn_lines[i]
      if (index(l, "SOFEL_REQUIRE_") > 0) {
        if (l ~ /SOFEL_REQUIRE_TESTDATA/) req_td = 1
        if (l ~ /SOFEL_REQUIRE_EXTRA_FONTS/) req_ef = 1
        if (l ~ /SOFEL_REQUIRE_HB_DUMP/) req_hb = 1
        if (l ~ /SOFEL_REQUIRE_FT_DUMP/) req_ft = 1
        if (l ~ /SOFEL_REQUIRE_GHC_WASM/) req_gw = 1
      }
      if (index(l, "paths::require") > 0) { req_td = 1; req_ft = 1; req_hb = 1 }
      if (index(l, "walk(") > 0 || index(l, "read_dir(") > 0) has_dir_walk = 1
    }
    # Pass 2: check resource-bound silent skip branches.
    has_skip_branch = 0
    skip_line = fn_start_line
    res_ctx = 0
    for (i = 1; i <= fn_len; i++) {
      l = fn_lines[i]
      l_clean = l
      gsub(/!cfg!\(debug_assertions\)/, "", l_clean)
      gsub(/#\[rustfmt::skip\]/, "", l_clean)
      gsub(/\.skip\(/, "(", l_clean)
      gsub(/\.skip_while\(/, "(", l_clean)

      # Track lines touching external resources or cfg!(debug_assertions)
      if (l ~ /SOFEL_TESTDATA|target\/testdata|paths::testdata/) has_testdata = 1
      if (l ~ /extra-fonts/) has_extra = 1
      if (l ~ /SOFEL_FT_DUMP|paths::ft_dump/) has_ft_dump = 1
      if (l ~ /SOFEL_FT_BROTLI_DUMP/) has_ft_brotli = 1
      if (l ~ /SOFEL_FT_PNG_DUMP/) has_ft_png = 1
      if (l ~ /SOFEL_HB_DUMP|paths::hb_dump/) has_hb_dump = 1
      if (l ~ /SOFEL_PS_NATIVE_CORPUS/) has_ps_corpus = 1
      if (l ~ /SOFEL_GHC_WASM/) has_ghc_wasm = 1
      if (l_clean ~ /cfg!\(debug_assertions\)/) has_debug_cfg = 1

      # 1. Affirmative cfg!(debug_assertions) causing return/continue/None without SOFEL_REQUIRE_*
      if (l_clean ~ /cfg!\(debug_assertions\)/ && !(req_td || req_ef || req_hb || req_ft || req_gw)) {
        res_ctx = 6
      }
      # 2. SOFEL_FT_BROTLI_DUMP / SOFEL_FT_PNG_DUMP / SOFEL_PS_NATIVE_CORPUS conditional skip
      if (l ~ /(SOFEL_FT_BROTLI_DUMP|SOFEL_FT_PNG_DUMP|SOFEL_PS_NATIVE_CORPUS)/ &&
          (l ~ /is_none\(|let[[:space:]]+Some/ || (i + 1 <= fn_len && fn_lines[i + 1] ~ /is_none\(/))) {
        has_skip_branch = 1; skip_line = fn_start_line + i - 1
      }
      if ((l ~ /png_dump\.is_none\(\)/) && has_ft_png) {
        has_skip_branch = 1; skip_line = fn_start_line + i - 1
      }
      # 3. SOFEL_HB_DUMP missing -> return/None/skip branch without SOFEL_REQUIRE_HB_DUMP
      if (has_hb_dump && !req_hb) {
        if (l ~ /(hb_dump|hb|with_hb|SOFEL_HB_DUMP).*(\.exists\(\)|is_none\(|is_some\(|let[[:space:]]+Some)/ ||
            (l ~ /if[[:space:]]+!?with_hb/) ||
            (l ~ /Path::new\(&?hb\)\.exists\(\)/)) {
          res_ctx = 4
        }
      }
      # 4. testdata/extra-fonts missing -> return/continue/None/if-let-Ok without SOFEL_REQUIRE_TESTDATA / SOFEL_REQUIRE_EXTRA_FONTS
      if ((has_testdata || has_extra) && !(req_td || req_ef) && !has_dir_walk) {
        if (l ~ /if[[:space:]]+let[[:space:]]+Ok\(/ && l ~ /(testdata|extra-fonts|read\(|read_to_string\(|open\()/) {
          has_skip_branch = 1; skip_line = fn_start_line + i - 1
        }
        if (l ~ /let[[:space:]]+Ok\(/ && l ~ /else[[:space:]]*\{/ && (l ~ /read\(/ || l ~ /read_to_string\(/ || l ~ /open\(/)) {
          res_ctx = 2
        }
        if (l ~ /let[[:space:]]+Ok\(/ && i + 1 <= fn_len && fn_lines[i + 1] ~ /else[[:space:]]*\{/) {
          if (l ~ /read\(/ || l ~ /read_to_string\(/ || l ~ /open\(/ || fn_lines[i + 1] ~ /read\(/) res_ctx = 2
        }
        if (l ~ /\.exists\(\)/ && l ~ /(^|[^A-Za-z0-9_])(p|path|dir|testdata|hb|font|file)/) {
          res_ctx = 2
        }
      }
      # 5. Track return/continue/None within skip branch
      if (res_ctx > 0) {
        if (l ~ /(^|[^A-Za-z0-9_])(return|continue|None)([^A-Za-z0-9_]|$)/) {
          if ((res_ctx == 4 && !req_hb) || (res_ctx == 2 && !(req_td || req_ef)) || (res_ctx == 6 && !(req_td || req_ef || req_hb || req_ft || req_gw))) {
            has_skip_branch = 1; skip_line = fn_start_line + i - 1
            res_ctx = 0
          }
        }
        if (l ~ /^[[:space:]]*\}[[:space:]]*$/ && i > 1) res_ctx = 0
      }
      if (has_hb_dump && !req_hb && l ~ /if[[:space:]]+hb_dump\.exists\(\)/) {
        has_skip_branch = 1; skip_line = fn_start_line + i - 1
      }
      if (has_hb_dump && !req_hb && l ~ /let[[:space:]]+with_hb[[:space:]]*=[[:space:]]*hb_dump\.exists\(\)/) {
        has_skip_branch = 1; skip_line = fn_start_line + i - 1
      }
    }
    if (has_skip_branch) {
      record_issue("silent-skip", rel ":" skip_line, pkg "::" fn_name)
    }
  }
  BEGIN {
    while ((getline line < pkgs_file) > 0) {
      split(line, a, "\t")
      dir_to_pkg[a[1]] = a[2]
    }
    close(pkgs_file)

    ci_cargo_n = 0; ci_script_n = 0
    while ((getline line < cmds_file) > 0) {
      split(line, a, "\t")
      if (a[1] == "cargo_test") {
        ci_cargo_n++
        ci_envs[ci_cargo_n] = a[3]
        ci_ignored[ci_cargo_n] = a[4]
        ci_pkgs[ci_cargo_n] = a[5]
        ci_tgts[ci_cargo_n] = a[6]
        ci_exact[ci_cargo_n] = a[7]
        ci_filters[ci_cargo_n] = a[8]
      } else if (a[1] == "script_run") {
        ci_script_n++
        ci_sc_envs[ci_script_n] = a[3]
        ci_sc_path[ci_script_n] = a[4]
        ci_sc_mode[ci_script_n] = a[5]
      }
    }
    close(cmds_file)

    # First pass over .rs files: find #[cfg(test)] mod <name> / #[path = "..."] inclusions
    while ((getline fpath < rs_list) > 0) {
      rel = substr(fpath, length(root) + 2)
      rs_files[++rs_n] = fpath
      rs_rels[rs_n] = rel
      if (rel ~ /\/tests\//) {
        is_test_file[rel] = 1
        rs_relevant[rel] = 1
        continue
      }
      pending_cfg_test = 0
      pending_path = ""
      while ((getline line < fpath) > 0) {
        if (index(line, "#[test]") > 0 || index(line, "#[ignore") > 0 || index(line, "#[cfg(test)]") > 0 || index(line, "SOFEL_REQUIRE_") > 0) {
          rs_relevant[rel] = 1
        }
        if (index(line, "#[cfg(test)]") > 0 && line ~ /^[[:space:]]*#\[cfg\(test\)\]/) {
          pending_cfg_test = 1
          pending_path = ""
        } else if (pending_cfg_test && index(line, "#[path") > 0 && match(line, /#\[path[[:space:]]*=[[:space:]]*"[^"]+"/)) {
          p_attr = substr(line, RSTART, RLENGTH)
          sub(/^.*"/, "", p_attr); sub(/"$/, "", p_attr)
          pending_path = p_attr
        } else if (pending_cfg_test && index(line, "mod ") > 0 && match(line, /^[[:space:]]*(pub[[:space:]]+)?mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*;/)) {
          m_name = substr(line, RSTART, RLENGTH)
          sub(/^.*mod[[:space:]]+/, "", m_name); sub(/[[:space:]]*;.*$/, "", m_name)
          base_dir = dirname_of(rel)
          if (pending_path != "") {
            target_rel = (base_dir == "" ? "" : base_dir "/") pending_path
          } else {
            target_rel = (base_dir == "" ? "" : base_dir "/") m_name ".rs"
          }
          is_test_file[target_rel] = 1
          rs_relevant[target_rel] = 1
          pending_cfg_test = 0
          pending_path = ""
        } else if (line !~ /^[[:space:]]*(#\[|\/\/|$)/) {
          pending_cfg_test = 0
          pending_path = ""
        }
      }
      close(fpath)
    }
    close(rs_list)

    # Second pass over .rs files: check 1 (ignored tests), 2a (silent skips), 2b (SOFEL_REQUIRE_* references)
    for (idx = 1; idx <= rs_n; idx++) {
      fpath = rs_files[idx]
      rel = rs_rels[idx]
      if (!rs_relevant[rel] && !is_test_file[rel]) continue
      pkg = resolve_pkg(rel)
      tgt = ""
      if (match(rel, /\/tests\/[^\/]+\.rs$/)) {
        tgt = substr(rel, RSTART + 7, RLENGTH - 10)
      }
      rs_in_block_comment = 0; rs_in_str = 0; rs_in_raw_str = 0; rs_raw_hashes = 0
      attr_test = 0; attr_ignore = 0; attr_cfg_test = 0
      brace_depth = 0; cfg_test_depth = -1
      in_fn = 0; fn_depth = 0; fn_name = ""; fn_start = 0; fn_len = 0; delete fn_lines
      ln = 0
      while ((getline raw < fpath) > 0) {
        ln++
        code = strip_comments_and_strings(raw)
        raw_nocom = raw
        if (raw_nocom ~ /^[[:space:]]*\/\//) raw_nocom = ""
        if (index(raw_nocom, "SOFEL_REQUIRE_") > 0 && raw_nocom ~ /SOFEL_REQUIRE_(TESTDATA|EXTRA_FONTS|HB_DUMP|GHC_WASM)/) {
          rest = raw_nocom
          while (match(rest, /SOFEL_REQUIRE_(TESTDATA|EXTRA_FONTS|HB_DUMP|GHC_WASM)/)) {
            rv = substr(rest, RSTART, RLENGTH)
            if (pkg != "" && !seen_2b_rust[pkg, tgt, rv]++) {
              loc_2b_rust[pkg, tgt, rv] = rel ":" ln
            }
            rest = substr(rest, RSTART + RLENGTH)
          }
        }
        # Classification 1: #[test] + #[ignore]
        if (index(code, "#[") > 0) {
          if (code ~ /#\[test\]/) attr_test = 1
          if (code ~ /#\[ignore([[:space:]]*=|[[:space:]]*\])/) attr_ignore = 1
          if (code ~ /#\[cfg\(test\)\]/) attr_cfg_test = 1
        }

        if ((index(code, "fn ") > 0 || index(code, "fn\t") > 0) && match(code, /(^|[^A-Za-z0-9_])fn[[:space:]]+[A-Za-z_][A-Za-z0-9_]*/)) {
          f_tok = substr(code, RSTART, RLENGTH)
          sub(/^.*fn[[:space:]]+/, "", f_tok)
          if (attr_test && attr_ignore) {
            if (!check_ignored_in_ci(pkg, tgt, f_tok)) {
              record_issue("unexecuted-ignored", rel ":" ln, pkg "::" f_tok)
            }
          }
          if (!in_fn && (is_test_file[rel] || cfg_test_depth >= 0 || attr_test || attr_cfg_test)) {
            in_fn = 1
            fn_depth = brace_depth
            fn_name = f_tok
            fn_start = ln
            delete fn_lines
            fn_len = 1
            fn_lines[1] = raw_nocom
          }
          attr_test = 0; attr_ignore = 0; attr_cfg_test = 0
        } else {
          if (code ~ /#\[cfg\(test\)\]/ && cfg_test_depth < 0) {
            # Wait for opening brace on this or next lines
          }
          if (trim(code) != "" && code !~ /^[[:space:]]*#\[/) {
            if (code !~ /^pub[[:space:]]*$/ && code !~ /^async[[:space:]]*$/ && code !~ /^unsafe[[:space:]]*$/) {
              if (code ~ /[;{]/ && code !~ /fn[[:space:]]+/) {
                attr_test = 0; attr_ignore = 0
              }
            }
          }
        }

        if (in_fn && ln > fn_start) {
          fn_lines[++fn_len] = raw_nocom
        }

        delta = count_braces(code)
        if (attr_cfg_test && delta > 0 && cfg_test_depth < 0) {
          cfg_test_depth = brace_depth
          attr_cfg_test = 0
        } else if (code ~ /mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*\{/ && cfg_test_depth < 0 && is_test_file[rel]) {
          # handled by is_test_file
        }
        brace_depth += delta
        if (cfg_test_depth >= 0 && brace_depth <= cfg_test_depth) {
          cfg_test_depth = -1
        }
        if (in_fn && brace_depth <= fn_depth && delta < 0) {
          analyze_rust_fn(rel, pkg, fn_name, fn_start, fn_len)
          in_fn = 0; fn_len = 0; delete fn_lines
        }
      }
      if (in_fn) {
        analyze_rust_fn(rel, pkg, fn_name, fn_start, fn_len)
        in_fn = 0; fn_len = 0; delete fn_lines
      }
      close(fpath)
    }

    # Verify 2b for Rust packages/targets (SOFEL_REQUIRE_* references)
    for (k in seen_2b_rust) {
      split(k, parts, SUBSEP)
      p = parts[1]; t = parts[2]; rv = parts[3]
      if (!check_2b_rust(p, t, rv)) {
        record_issue("unenforced-require", loc_2b_rust[p, t, rv], (t == "" ? p : p "::" t) " (" rv ")")
      }
    }

    # Check C test files (crates/sofel-capi/tests/c/*.c) for 2a and 2b
    while ((getline cpath < c_list) > 0) {
      rel = substr(cpath, length(root) + 2)
      ln = 0; pending_null_check = 0; null_line = 0; has_req_in_block = 0
      while ((getline line < cpath) > 0) {
        ln++
        if (line ~ /^[[:space:]]*\/\*/ || line ~ /^[[:space:]]*\*/) continue
        if (line ~ /SOFEL_REQUIRE_(TESTDATA|EXTRA_FONTS|HB_DUMP|GHC_WASM)/) {
          has_req_in_block = 1
          rest = line
          while (match(rest, /SOFEL_REQUIRE_(TESTDATA|EXTRA_FONTS|HB_DUMP|GHC_WASM)/)) {
            rv = substr(rest, RSTART, RLENGTH)
            if (!seen_2b_capi[rv]++) loc_2b_capi[rv] = rel ":" ln
            rest = substr(rest, RSTART + RLENGTH)
          }
        }
        if (line ~ /read_testdata\(/ && !(line ~ /SOFEL_REQUIRE_/)) {
          pending_null_check = 1; has_req_in_block = 0
        } else if (pending_null_check && line ~ /if[[:space:]]*\([[:space:]]*[A-Za-z_][A-Za-z0-9_]*[[:space:]]*==[[:space:]]*NULL/) {
          null_line = ln
        } else if (null_line > 0 && line ~ /return[[:space:]]*;/) {
          if (!has_req_in_block) {
            record_issue("silent-skip", rel ":" null_line, "capi-c-test")
          }
          pending_null_check = 0; null_line = 0
        } else if (line ~ /\}/) {
          if (null_line > 0) { pending_null_check = 0; null_line = 0 }
        }
      }
      close(cpath)
    }
    close(c_list)

    for (rv in seen_2b_capi) {
      # All CI invocations of scripts/test-capi.sh must enforce every SOFEL_REQUIRE_* used in test.c.
      if (!check_2b_script("scripts/test-capi.sh", rv)) {
        record_issue("unenforced-require", loc_2b_capi[rv], "scripts/test-capi.sh (" rv ")")
      }
    }

    # Check shell test scripts (scripts/tests/test-*.sh) for 2a and 2b
    while ((getline spath < sh_list) > 0) {
      rel = substr(spath, length(root) + 2)
      ln = 0; res_line = 0; has_res = 0; has_req_guard = 0; heredoc_end = ""
      while ((getline line < spath) > 0) {
        ln++
        if (heredoc_end != "") {
          if (line == heredoc_end) heredoc_end = ""
          continue
        }
        if (line ~ /^[[:space:]]*#/) continue
        if (match(line, /<<-?[[:space:]]*(\047[A-Za-z0-9_]+\047|"[A-Za-z0-9_]+"|[A-Za-z0-9_]+)/)) {
          hd = substr(line, RSTART, RLENGTH)
          sub(/^<<-?[[:space:]]*/, "", hd)
          gsub(/[\047"]/, "", hd)
          heredoc_end = hd
        }
        if (line ~ /\$\{?SOFEL_REQUIRE_(TESTDATA|EXTRA_FONTS|HB_DUMP|GHC_WASM)/) {
          has_req_guard = 1
          rest = line
          while (match(rest, /\$\{?SOFEL_REQUIRE_(TESTDATA|EXTRA_FONTS|HB_DUMP|GHC_WASM)/)) {
            rv = substr(rest, RSTART, RLENGTH)
            sub(/^\$\{?/, "", rv)
            if (!seen_2b_sh[rel, rv]++) loc_2b_sh[rel, rv] = rel ":" ln
            rest = substr(rest, RSTART + RLENGTH)
          }
        }
        if (line ~ /(SOFEL_TESTDATA|target\/testdata|extra-fonts|SOFEL_FT_DUMP|SOFEL_HB_DUMP|SOFEL_GHC_WASM)/) {
          has_res = 1; res_line = ln; has_req_guard = 0
        }
        if (has_res && line ~ /(^|[[:space:];])exit[[:space:]]+0([[:space:];]|$)/ && !has_req_guard) {
          record_issue("silent-skip", rel ":" ln, rel)
          has_res = 0
        }
        if (line ~ /^[[:space:]]*fi[[:space:]]*$/) {
          has_res = 0; has_req_guard = 0
        }
      }
      close(spath)
    }
    close(sh_list)

    for (k in seen_2b_sh) {
      split(k, parts, SUBSEP)
      s_rel = parts[1]; rv = parts[2]
      if (!check_2b_script(s_rel, rv)) {
        record_issue("unenforced-require", loc_2b_sh[s_rel, rv], s_rel " (" rv ")")
      }
    }

    # Classification 3: --skip flags
    while ((getline line < skips_file) > 0) {
      split(line, a, "\t")
      record_issue(a[1], a[2], a[3])
    }
    close(skips_file)

    printf "%d\n", total_skips
  }
' "$tmp/pkgs.tsv"
