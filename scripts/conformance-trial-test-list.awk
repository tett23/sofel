# The runner logs one file per libtest binary so parallel jobs cannot mix lines.
/^test .* \.\.\. / {
    line = $0
    sub(/^test /, "", line)
    test = line
    sub(/ \.\.\. .*/, "", test)
    sub(/^.* \.\.\. /, "", line)
    if (line ~ /^(ok|FAILED|ignored)(,|$)/) {
        sub(/,.*/, "", line)
        print target "\t" test "\t" line
        observed++
        test = ""
    }
    next
}
/^(ok|FAILED|ignored)(,|$)/ && test != "" {
    sub(/,.*/, "")
    print target "\t" test "\t" $0
    observed++
    test = ""
    next
}
/^test result: / {
    expected += $4 + $6 + $8
    summaries++
}
END {
    if (summaries == 0 || observed != expected) {
        printf "%s: incomplete libtest list (%d of %d)\n", target, observed, expected > "/dev/stderr"
        exit 1
    }
}
