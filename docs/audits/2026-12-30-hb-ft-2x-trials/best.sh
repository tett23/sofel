#!/bin/sh
# usage: best.sh FILE...  - the least value of each column over several runs of the same items
gawk -F'\t' -v OFS='\t' '{k=$1 FS $2; if(!(k in n)){o[++c]=k;nf[k]=NF} n[k]++; for(i=4;i<=NF;i++)if($i!=""&&(!((k,i) in v)||$i+0<v[k,i]+0))v[k,i]=$i; r[k]=$3}
END{for(j=1;j<=c;j++){k=o[j]; s=k OFS r[k]; for(i=4;i<=nf[k];i++)s=s OFS v[k,i]; print s}}' "$@"
