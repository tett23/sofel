def epoch: fromdateiso8601;
def elapsed($a; $b): if $a == null or $b == null then null else (($b | epoch) - ($a | epoch)) end;
def jobs: [$pages[] | .jobs[]];
def compare_step: first(.steps[] | select(.name == "Compare with FreeType and HarfBuzz"));
$run[0] as $run
| ([jobs[] | select(.name == "ci-result (conformance trial)")][0] // {}) as $gate
| if $run.status != "completed" then
    error("incomplete conformance trial")
  else
    {
      pair: $pair, mode: $mode, run_id: $run.id, sha: $run.head_sha,
      conclusion: $run.conclusion, gate: ($gate.conclusion // "missing"),
      wall_seconds: elapsed($run.created_at; $gate.completed_at),
      conformance: [
        jobs[] | select(.name | startswith("conformance ("))
        | . as $job
        | {
            name, conclusion, runner_name, labels,
            runner_seconds: elapsed(.started_at; .completed_at),
            queue_seconds: (if .created_at then elapsed(.created_at; .started_at) else null end),
            phases: (if any(.steps[]; .name == "Compare with FreeType and HarfBuzz" and .completed_at != null)
              then (compare_step | {
                preparation: elapsed($job.started_at; .started_at),
                test: elapsed(.started_at; .completed_at),
                later: elapsed(.completed_at; $job.completed_at)
              }) else null end)
          }
      ]
    }
  end
