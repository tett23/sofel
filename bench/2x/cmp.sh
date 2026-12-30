#!/bin/sh
# usage: cmp.sh BEFORE AFTER [MINCHANGE]  - sofel cycles after/before and the ratios to the references
cd /private/tmp/claude/sofel-2x/out
gawk -F'\t' -v m="${3:-0.05}" 'function r(a,b){return (b!=""&&b>0)?sprintf("%.2f",a/b):"-"}
FNR==NR{a[$1"\t"$2]=$5;ai[$1"\t"$2]=$6;next}{k=$1"\t"$2; if(k in a&&a[k]>0&&$5>0){x=$5/a[k];s+=log(x);n++; if(x<1-m||x>1+m)printf "%.2f\tins %.2f\tFT %s\tHB %s\t%s\n",x,$6/ai[k],r($5,$8),r($5,$11),$1": "$2}}END{printf "geomean %.3f over %d\n",exp(s/n),n}' $1.tsv $2.tsv | sort -n
