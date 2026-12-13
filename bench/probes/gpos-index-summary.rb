require "csv"

def median(values)
  sorted = values.sort
  (sorted[(sorted.size - 1) / 2] + sorted[sorted.size / 2]).fdiv(2)
end

def summarize(rows)
  times = rows.map { |row| Integer(row["sofel_ns"]) }
  center = median(times)
  [center, median(times.map { |time| (time - center).abs })]
end

runs = CSV.read(ARGV.fetch(0), headers: true, col_sep: "\t")
puts %w[platform scenario candidate base_us base_MAD-us candidate_us candidate_MAD-us
        paired_delta-pct AA_delta-pct hb_us hb_speed_ratio sofel_allocs sofel_bytes hb_match].join("\t")
runs.group_by { |row| [row["platform"], row["scenario"]] }.each do |(platform, scenario), samples|
  blocks = samples.group_by { |row| row["block"] }.values
  controls, treatments = blocks.partition { |block| block.all? { |r| r["variant"] == "A" } }
  control_deltas = controls.map do |control|
    ns = control.map { |r| Integer(r["sofel_ns"]) }
    (ns.values_at(1, 2).sum.fdiv(ns.values_at(0, 3).sum) - 1) * 100
  end
  %w[B C D E].each do |variant|
    paired = treatments.select { |block| block.any? { |r| r["variant"] == variant } }
    next if paired.empty?
    compare = paired.map { |block| block.partition { |r| r["variant"] == "A" } }
    base, trial = compare.transpose.map { |parts| parts.flatten(1) }
    base_median, base_mad = summarize(base)
    trial_median, trial_mad = summarize(trial)
    deltas = compare.map do |a, b|
      (b.sum { |row| row["sofel_ns"].to_i }.fdiv(a.sum { |row| row["sofel_ns"].to_i }) - 1) * 100
    end
    hb_ns = median(trial.map { |row| row["hb_ns"].to_i })
    hb_ratio = hb_ns.zero? ? "-" : format("%.3f", hb_ns / trial_median)
    fields = [platform, scenario, variant, *( [base_median, base_mad, trial_median, trial_mad].map { |n| format("%.3f", n / 1000) }),
      deltas.map { |n| format("%.2f", n) }.join(","), control_deltas.map { |n| format("%.2f", n) }.join(","),
      format("%.3f", hb_ns / 1000), hb_ratio,
      trial.map { |r| r["allocs"] }.uniq.join(","), trial.map { |r| r["bytes"] }.uniq.join(","),
      hb_ns.zero? ? "-" : (trial.first["sofel_digest"] == trial.first["hb_digest"])]
    puts fields.join("\t")
  end
end
