# フォントに由来する攻撃手法の調査

フォントを入口にした攻撃の事例を、公表された資料から集め、sofel にどの種類が残るかを整理した。
sofel は Rust で書いたフォントエンジンで、`unsafe` を C の ABI のクレート `sofel-capi` だけに許す。
結論として、過去の重大な事例の多くはパーサとバイトコードのインタプリタのメモリ破壊であり、安全な Rust では範囲外の書き込みにはならない。
しかし、資源の枯渇、panic による停止、C の ABI の `unsafe`、表示と文字の食い違いを使う攻撃は、言語に関係なく残る。
このうち資源の枯渇には、FreeType、HarfBuzz、OTS と同じく、明示した上限で備える必要がある。
残りの種類への備えは 6 節に書く。

## 調査の方法と表記

調査は 2026-12-08 に行った。
事例は、NVD、ベンダーのアドバイザリ、Google Project Zero の記事、研究者の記事と論文から集めた。
NVD の記述は、NVD の API（`services.nvd.nist.gov/rest/json/cves/2.0?cveId=...`）で取った説明文による。
上限の値は、手元の上流のソースで確かめた。
版は、FreeType と HarfBuzz が `testdata.lock` の版（FreeType `37515cf5`、HarfBuzz `3df40d9b`）である。
OTS は `testdata.lock` に無いので、[khaledhosny/ots](https://github.com/khaledhosny/ots) の `c5d249c` を別に取得して読んだ。
以下、上流のソースは `FreeType src/...` のようにリポジトリの中のパスで書く。

確かめられなかったことは「未確認」と書き、末尾にまとめた。
各項目の出典は、項目の中の URL か、上流のソースのパスである。

## 1. パーサとラスタライザのメモリ破壊

### Windows のカーネルのフォント処理

Windows は長くカーネルの中でフォントを解析していたので、フォントのバグがそのまま権限の昇格につながった。
以下、CISA KEV は米国 CISA が公表する「実際に悪用された脆弱性の一覧」、RCA は Project Zero の根本原因の分析の記事を指す。

- CVE-2011-3402（Duqu）は、`win32k.sys` の TrueType の解析の脆弱性である。Word 文書の細工したフォントからリモートコード実行に至り、2011 年 11 月に Duqu が実際に悪用した（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2011-3402)、[アドバイザリ 2639658](http://technet.microsoft.com/security/advisory/2639658)）。根本原因は公表されていない。
- CVE-2015-2426 は、`atmfd.dll`（Adobe Type Manager Library）の buffer underflow で、細工した OpenType フォントでリモートコード実行に至る（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2015-2426)、[MS15-078](https://docs.microsoft.com/en-us/security-updates/securitybulletins/2015/ms15-078)）。Hacking Team の流出物から見つかった（[Trend Micro](http://blog.trendmicro.com/trendlabs-security-intelligence/a-look-at-the-open-type-font-manager-vulnerability-from-the-hacking-team-leak/)。本文は未読）。
- CVE-2015-0093 と CVE-2015-3052 は、同じ charstring のインタプリタの `blend` 演算子のバグで、Windows の ATMFD と Adobe Reader の CoolType の両方に影響した（[Project Zero](https://projectzero.google/2015/07/one-font-vulnerability-to-rule-them-all.html)）。
  `blend` は符号付き16ビットの数 n をポップするが、負の n を検査しなかったので、スタックポインタがスタックの外へ動いた。
  PoC は、一つの PDF で Reader のリモートコード実行からサンドボックスの脱出までを行った。
- Project Zero の j00ru は、2015 年 5 月から 2016 年 4 月までの Windows のカーネルのフォントの fuzzing で、16 件の脆弱性を見つけた（win32k の TrueType が 7 件、ATMFD の OpenType が 9 件）（[Project Zero](https://projectzero.google/2016/06/a-year-of-windows-kernel-font-fuzzing-1_27.html)）。
- CVE-2020-0938 と CVE-2020-1020 は、Adobe Type Manager Library の Type 1 の Multiple Master の処理の欠陥で、CISA KEV に入っている（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2020-0938)、[ADV200006](https://portal.msrc.microsoft.com/en-us/security-guidance/advisory/adv200006)）。

その後、Windows 10 はフォントの解析を、AppContainer に閉じ込めた `fontdrvhost.exe` に移した。
1703 からはすべてのフォントを `fontdrvhost` で処理するので、ADV200006 は Windows 10 での影響を AppContainer の中のコード実行に限られるとした（[ADV200006](https://portal.msrc.microsoft.com/en-us/security-guidance/advisory/adv200006)、[SANS ISC](https://isc.sans.edu/diary/25936)、[Microsoft のベースライン](https://techcommunity.microsoft.com/blog/microsoft-security-baselines/dropping-the-untrusted-font-blocking-setting/701068)）。

### FreeType

FreeType の事例は、確保の大きさの計算の誤りから範囲外の書き込みに至る型が多い。

- CVE-2020-15999 は、`Load_SBit_Png` が PNG の幅と高さを16ビットに切り詰めて確保し、libpng には32ビットの値を渡したことによる heap overflow である（[Project Zero の RCA](https://googleprojectzero.github.io/0days-in-the-wild/0day-RCAs/2020/CVE-2020-15999.html)）。
  Chrome の 0-day として実際に悪用され、Windows のカーネルの CVE-2020-17087 と鎖にされた。
  今の FreeType は、幅か高さが `0x7FFF` を超える PNG を拒む（FreeType `src/sfnt/pngshim.c:339`）。
- CVE-2025-27363 は、TrueType GX と可変フォントの subglyph の解析で、符号付きの short を符号なしの long に入れてから定数を足して wrap し、小さく確保した後に範囲外へ書くものである（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2025-27363)、[Meta のアドバイザリ](https://www.facebook.com/security/advisories/cve-2025-27363)）。CISA KEV に入っている。
- CVE-2014-9659 は、CFF の charstring でヒントマスクの後に追加のヒントを受け付け、スタックがあふれるものである（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2014-9659)）。
- CVE-2014-9668 は、WOFF の `woff_open_font` で offset と length の和があふれ、heap overflow に至るものである（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2014-9668)）。
- CVE-2014-9661（Type 42 の use-after-free）と CVE-2022-27404（`sfnt_init_face` の heap overflow）もある（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2014-9661)、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2022-27404)）。
- COLRv1 の paint の解析では、OSS-Fuzz が heap overflow を見つけた（[OSV-2021-553](https://osv.dev/vulnerability/OSV-2021-553)。詳細は未確認）。
  Chrome は、`tt_face_get_paint` の脆弱性が見つかるまで10か月以上かかったと書いている（[Chrome のブログ](https://developer.chrome.com/blog/memory-safety-fonts)）。

### Apple

Apple の事例は、文書化されていない命令と、命令の処理の欠陥が入口になった。

- CVE-2023-41990（Operation Triangulation）は、Apple だけが持つ、文書化されていない TrueType の命令 `ADJUST` の脆弱性である（[Securelist](https://securelist.com/operation-triangulation-the-last-hardware-mystery/111669/)、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2023-41990)）。
  この命令は1990年代の初めからあり、修正で削除された。
  iMessage の添付から始まり、利用者の操作を要しない（0-click の）攻撃の連鎖の入口で、Securelist はコメント欄で添付が PDF だったと答えている。
- CVE-2020-27930 は、`libType1Scaler.dylib` の Type 1 の `callothersubr` が、非標準の othersubr で負の n を受けたときにスタックポインタを検査せずに動かしたものである（[Project Zero の RCA](https://googleprojectzero.github.io/0days-in-the-wild/0day-RCAs/2020/CVE-2020-27930.html)）。Safari のリモートコード実行の連鎖に使われた。
- なお、FORCEDENTRY（CVE-2021-30860）は PDF の JBIG2 デコーダの整数あふれで、フォントとは関係がない（[Project Zero](https://projectzero.google/2021/12/a-deep-dive-into-nso-zero-click.html)）。

### PDF のリーダー、X11、ブラウザ

フォントの解析は、文書のリーダーや Web ブラウザの攻撃面にもなる。

- CVE-2010-2883 は、Adobe Reader の CoolType が `SING` テーブルの長い欄でスタックをあふれさせるものである（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2010-2883)）。
- libXfont の BDF と PCF にも、範囲外の読み書きと NULL の参照があった。
  CVE-2015-1802（BDF の property の数の検査の欠けによる範囲外の書き込み、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2015-1802)）、CVE-2015-1803（NULL の参照、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2015-1803)）、CVE-2015-1804（metrics の型変換の誤り、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2015-1804)）、CVE-2017-13722（`pcfGetProperties` の境界の検査の欠けによる範囲外の読み込み、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2017-13722)）、CVE-2017-13720（パターンの照合の範囲外の読み込み、[NVD](https://nvd.nist.gov/vuln/detail/CVE-2017-13720)）である。
- CVE-2010-1028 は、Firefox の WOFF の伸長の整数あふれである（[NVD](https://nvd.nist.gov/vuln/detail/CVE-2010-1028)）。
  Firefox には、WOFF2 の `ConvertWOFF2ToTTF` と `ReconstructGlyf` の heap-buffer-overflow の報告もある（[bug 1252407](https://bugzilla.mozilla.org/show_bug.cgi?id=1252407)、[bug 1270537](https://bugzilla.mozilla.org/show_bug.cgi?id=1270537)。CVE の番号は未確認）。
- OTS は、システムのフォントの処理を Web フォントの最前線に出す危険を理由に作られ、Chromium と Firefox に組み込まれている（OTS `README.md:1-21`）。

## 2. バイトコードと仮想機械

フォントはプログラムを含むので、インタプリタの上限の欠けが、無限ループやスタックの破壊につながる。
上流の実装は、次の上限で備えている。

### TrueType のヒントの命令

- FreeType は、一回の実行の命令の数を `TT_CONFIG_OPTION_MAX_RUNNABLE_OPCODES` = 1000000 に限り、超えると `Execution_Too_Long` とする（FreeType `include/freetype/config/ftoption.h:809-821`、`src/truetype/ttinterp.c:6867`）。
- FreeType は、`LOOPCALL` の累計と負のジャンプの回数にも、点の数と CVT の大きさから決める同じ上限を置き、上限は `100 * グリフの数` で頭打ちにする（FreeType `src/truetype/ttinterp.c:3267`、`:3589`、`:7564-7582`）。
- コードの範囲は `TT_MAX_CODE_RANGES` = 3 である（FreeType `src/truetype/ttinterp.h:51`）。
- スタックは `maxStackElements + max(maxStackElements / 2, 128)` の大きさで確保する。maxp の値が実際より小さいフォントがあるからである（FreeType `src/truetype/ttobjs.c:1131-1143`）。
- `ADJUST` の事例は、仕様に無いベンダーの命令が1990年代の初めから2023年まで残り、攻撃面になった例である（1 節）。

### CFF、Type 2、Type 1

- FreeType の CFF は、オペランドのスタックを `CFF_MAX_OPERANDS` = 48、サブルーチンの入れ子を `CFF_MAX_SUBRS_CALLS` = 16 に限る（FreeType `include/freetype/internal/psaux.h:1155-1156`、`src/psaux/cffdecode.c:604`、`:2155`）。
- FreeType の Type 1 は、サブルーチンの入れ子を `T1_MAX_SUBRS_CALLS` = 16、オペランドを `T1_MAX_CHARSTRINGS_OPERANDS` = 256 に限る（FreeType `include/freetype/config/ftoption.h:863`、`:874`）。
  `psaux.h:881`、`:889` にも8と32の定義があるが、`#if 0` の中にあり使われない（`psaux.h:874-891`）。
- FreeType の pshinter は、`BlueScale` を `1 / (青の帯の高さの最大)` までに抑える（FreeType `src/pshinter/pshglob.c:697-717`）。
- HarfBuzz の CFF は、サブルーチンの呼び出しの深さを `kMaxCallLimit` = 10、一回の解釈の演算の数を `HB_CFF_MAX_OPS` = 200000 に限る（HarfBuzz `src/hb-cff-interp-cs-common.hh:59`、`:157`、`src/hb-limits.hh:115`）。
- OTS の CFF は、`kMaxSubrNesting` = 10、`kMaxCharStringOps` = 64M、`kMaxNumberOfStemHints` = 96 を持つ（OTS `src/cff_charstring.cc:23-31`）。
- `blend`（CVE-2015-0093、3052）と `callothersubr`（CVE-2020-27930）は、どちらも負の数の検査漏れでスタックポインタが外へ出た事例である（1 節）。
- FreeType の CFF2 の上限は、この調査では確かめていない（未確認）。
- `seac` の再帰を突いた CVE は未確認である。

## 3. 資源の枯渇

資源の枯渇は、メモリ安全な実装でも起きる。
上流の実装は、伸長、再帰、グラフの循環、ルックアップの訪問に上限を置いている。

| 対象 | 上限 | 出典 |
| --- | --- | --- |
| WOFF2 の伸長後の大きさ（OTS） | 0 や圧縮後より小さい値を拒み、300 MiB まで | OTS `src/ots.cc:530-545`、`src/ots.h:235-236` |
| テーブルごとの伸長後の大きさ（OTS） | 150 MiB まで、合計も検査 | OTS `src/ots.cc:665`、`:688-691` |
| WOFF2 の伸長後の出力の大きさ（FreeType） | `WOFF2_DEFAULT_MAX_SIZE` = 30 MiB | FreeType `src/sfnt/sfwoff2.h:38`、`src/sfnt/sfwoff2.c:227` |
| 複合グリフの再帰（FreeType） | 深さ100。maxp の `maxComponentDepth` は信じない | FreeType `src/truetype/ttgload.c:1448-1460` |
| 複合グリフの操作と点の数（HarfBuzz） | 一グリフに64操作、200000点 | HarfBuzz `src/hb-limits.hh:119`、`:111` |
| COLR の深さ（HarfBuzz） | `HB_MAX_NESTING_LEVEL` = 64 | HarfBuzz `src/hb-limits.hh:53` |
| COLR の paint の再帰の深さ（OTS） | `kPaintRecursionLimit` = 256 | OTS `src/colr.cc:189`、`:644` |
| GSUB と GPOS の入れ子と訪問（HarfBuzz） | 入れ子64、ルックアップの訪問35000 | HarfBuzz `src/hb-limits.hh:53`、`:92` |
| バッファの長さと操作の数（HarfBuzz） | 入力の256倍と4096倍（下限はどちらも65536） | HarfBuzz `src/hb-limits.hh:32-48` |
| 部分集合の閉包と再配置（HarfBuzz） | 閉包12段、再配置500回 | HarfBuzz `src/hb-limits.hh:72`、`:284-288` |
| ラスタのバッファと寸法（HarfBuzz） | 1 GiB、自動の寸法は4096まで | HarfBuzz `src/hb-limits.hh:185`、`:194` |
| SVG（HarfBuzz） | 文書16 MiB、パスのセグメント262144 | HarfBuzz `src/hb-limits.hh:171`、`:131` |

COLRv1 については、仕様が paint のグラフを非循環と定め、経路の上の paint を追って循環を見つける擬似コードを示す。
循環を見つけた部分グラフは描かない（[OpenType の COLR](https://learn.microsoft.com/en-us/typography/opentype/spec/colr) の「Color glyphs as a directed acyclic graph」）。
OTS は、PaintColrLayers と PaintColrGlyph の訪れたものを記録して循環を見つける（OTS `src/colr.cc:44-51`、`:195-209`、`:407-412`）。
循環を見つけたフォントは、ビルドの選択 `colr-cycle-check`（既定は有効）で `OTS_COLR_CYCLE_CHECK` を定義したときに拒み、定義しないときは警告だけを出す（OTS `meson_options.txt:1`）。

gvar と avar2 に特有の DoS の事例は未確認である。
可変フォントのメモリ破壊としては、1 節の CVE-2025-27363 がある。

## 4. メモリ破壊でない攻撃

フォントが仕様どおりに正しくても、表示と文字の中身を食い違わせる攻撃は成り立つ。

- 2018〜2019年のフィッシングは、CSS に埋め込んだ WOFF と WOFF2 でグリフの割り当てを入れ替え、換字式の暗号にした（[Proofpoint](https://www.proofpoint.com/us/threat-insight/post/phishing-template-uses-fake-fonts-decode-content-and-evade-detection)）。
  ソースの文字列は暗号文なので、ソースを走査する検知を避けられる。
- Xiong らは、文字コードからグリフへの対応を操作して、利用者に見えず LLM が読むプロンプトを Web ページに入れた（[arXiv 2505.16957](https://arxiv.org/abs/2505.16957)、[Findings of EMNLP 2025](https://aclanthology.org/2025.findings-emnlp.376)）。
- Akamai は2026年3月に、グリフを付け替えたフォントで、AI のアシスタントが読む文と人が見る文を食い違わせられると報告した（[Akamai](https://www.akamai.com/blog/security/2026/mar/poisoned-typeface-a-simple-font-rendering-poisons-every-ai-assistant-and-only-microsoft-cares)）。
- Fifield と Egelman（FC 2015）は、グリフの画面上の寸法で1000を超えるブラウザを測り、34% を一意に識別した（[著者のページ](https://blues.cs.berkeley.edu/?p=152)。本文は未読で、抄録と抜粋による）。
- SVG-in-OpenType の仕様は、`<script>`、`<foreignObject>`、`<a>`、XSL などを禁じ、実装はそれらを無視しなければならないと定める（[OpenType の SVG](https://learn.microsoft.com/en-us/typography/opentype/spec/svg) の「SVG capability requirements and restrictions」）。

なお、1 節のメモリ破壊の事例では、文書がフォントを運ぶ手段に使われた。
Duqu は Word 文書、CVE-2010-2883 と `blend` の PoC と Operation Triangulation は PDF を使った（1 節）。

ホモグリフと IDN、フォントの処理の時間のサイドチャネルは、一次資料を確かめておらず未確認である。

## 5. 守り方

上流と主要な製品は、検証器、サンドボックス、fuzzing、メモリ安全な書き直しを組み合わせている。

- OTS は、フォントを解析して書き直す検証器である。テーブルは4バイトの境界にあり、ファイルの中にあり、長さが0でなく、1 GiB 以下であることを求める（OTS `src/ots.cc:640-665`）。COLR の循環の検出と CFF の上限も持つ（2 節、3 節）。
- Chrome は、Web フォントを rule of two（信頼できない入力、安全でない言語、高い権限のうち二つまでしか同時に満たさない、という Chrome の決まり）に従ってサンドボックスで処理し、OTS を通し、ライブラリを fuzzing している（[Chrome のブログ](https://developer.chrome.com/blog/memory-safety-fonts)）。
- Chrome は、Skia が使う FreeType を、Rust の Fontations（Skrifa）に置き換えた（同）。
  Chrome 128（2024年8月）でカラーフォントと CFF2 から使い始め、Chrome 133（2025年2月）で Linux、Android、ChromeOS の Web フォントに広げた。
  ブログの追記によれば、Chrome 136 でシステムのフォントに広げ、Chrome 145 で Blink から FreeType を外した。
  Skrifa は2024年6月から fuzzing され、39件の不具合が見つかったが、セキュリティ上重大なものは無かった。
- OSS-Fuzz は、2017年5月までに FreeType に10件の脆弱性を見つけた（[Google Security Blog](https://security.googleblog.com/2017/05/oss-fuzz-five-months-later-and.html)）。HarfBuzz の件数は未確認である。
- Windows は、フォントの解析を AppContainer の `fontdrvhost.exe` に移した（1 節）。

## 6. メモリ安全なエンジンに残る種類

1 節から 5 節の事例を、sofel のような Rust のエンジンに当てはめると、次の五つが残る。
この節の当てはめは、事例と Rust の仕様からの推論である。

第一に、資源の枯渇は言語では防げない。
命令の数、再帰の深さ、ルックアップの訪問、伸長の大きさ、COLR の循環には、FreeType、HarfBuzz、OTS と同じく、明示した上限が要る（2 節、3 節）。
fuzzing は、Rust の実装の Skrifa でも39件の不具合を見つけている（内訳は未確認）。

第二に、整数のあふれは、範囲外の書き込みにはならないが、計算の誤りか panic として残る。
Rust は、`overflow-checks` が有効なビルドではあふれで panic し、無効なビルド（`--release` の既定）では2の補数で wrap する（[Rust のリファレンス](https://doc.rust-lang.org/reference/expressions/operator-expr.html)、[Rust の本](https://doc.rust-lang.org/book/ch03-02-data-types.html)）。
CVE-2020-15999（16ビットへの切り詰め）と CVE-2025-27363（符号の変換と wrap）の型は、Rust では確保の大きさや計算の誤り、または panic として現れる。

第三に、C の ABI の境界での panic は、プロセスの abort になる。
Rust 1.81 からは、`extern "C"` の関数から抜けようとする panic は abort になる（[Rust 1.81.0](https://blog.rust-lang.org/2024/09/05/Rust-1.81.0/)）。
C の ABI の利用者から見ると、細工したフォントが panic を起こせれば、プロセスを止められる。

第四に、C の呼び出し側が渡すポインタと長さの正しさは、言語では守れない。
Skrifa も、`unsafe` をバイト列の型変換のクレート bytemuck に閉じ込めている（[Chrome のブログ](https://developer.chrome.com/blog/memory-safety-fonts)）。

第五に、表示と文字を食い違わせる攻撃（4 節）は、フォントが仕様どおりでも成り立つので、エンジンのメモリ安全とは関係がない。
この攻撃への備えは、フォントを使う側（表示と文字を比べる検査など）の問題で、この調査の範囲外とする。
また、`ADJUST` の事例から、実装する命令や機能を仕様のものに限ることは、攻撃面を減らす可能性がある。
PNG や Brotli のような下位の依存から問題が入ることも、Chrome のブログが挙げている。

## 未確認のまとめ

- Duqu（CVE-2011-3402）の根本原因。
- CVE-2020-15999 で PNG を運んだテーブル（`sbix` か `CBDT` か）。
- Firefox の WOFF2 のバグの CVE 番号。
- HarfBuzz の OSS-Fuzz の件数。
- Chrome と Firefox の Web フォントの CVE の網羅。
- `seac`、gvar、avar2 に特有の CVE。
- ホモグリフと IDN、時間のサイドチャネルの一次資料。
- FreeType の CFF2 の上限。
- Skrifa の fuzzing の39件の内訳。
- Fifield と Egelman の論文の本文と、Trend Micro の記事の本文。
