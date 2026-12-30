#!/bin/sh
# usage: sum.sh FILE [list-threshold]  - cycles ratios per category and the worst items
gawk -F'\t' -v th="${2:-0.5}" '
function cat(i,  c){c=i; sub(/^extra /,"",c); if(c~/^subset unicode/)return "subset range"; if(c~/^subset prep/)return "subset prepared"; if(c~/^subset/)return "subset"; if(c~/^first shaping/)return "first shaping"; if(c~/^shaping/)return "shaping"; split(c,w," "); if(w[1]=="outline"||w[1]=="native"||w[1]=="color"||w[1]=="v"||w[1]=="glyph"||w[1]=="cid"||w[1]=="vertical")return w[1]" "w[2]; return w[1]}
{for(k=0;k<2;k++){o=k?11:8; if($o!=""&&$o>0&&$5>0){r=$5/$o; key=cat($2)"\t"(k?"HB":"FT"); n[key]++; s[key]+=log(r); if(r>.5)b[key]++; if(!(key in m)||r>m[key]){m[key]=r;mi[key]=$1": "$2} if(!(key in q)||r<q[key])q[key]=r; T++; if(r<=.5)G++}}}
END{for(k in n)printf "%s\t%d\t%d\t%.2f\t%.2f\t%.2f\t%s\n",k,n[k],b[k]+0,exp(s[k]/n[k]),q[k],m[k],mi[k]; printf "ALL\t\t%d\tmet %d\n",T,G}' "$1" | sort
