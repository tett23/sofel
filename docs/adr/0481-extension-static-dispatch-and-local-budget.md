# ADR 0481: 拡張ルックアップの静的ディスパッチと局所レジスタ予算保持

Status: accepted-pending

## 文脈

[ADR 0480](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md) を適用した基準ツリー（`89a2556a`）に対し、`SOFEL_PAIRED_MS=250` のペア計測で採取した `sofel-bench` `shaping` 43 項目の対 HarfBuzz（以下 HB）幾何平均は、サイクル比が全項目 `0.3495`、温状態 22 項目 `0.4594`、冷状態 21 項目 `0.2624` であり、命令数比は全項目 `0.3545`、温状態 `0.4724`、冷状態 `0.2623` であった。
対 HB サイクル比 `0.50` 超は 16 項目（温状態 10 項目、冷状態 6 項目）残っており、冷状態の GSUB 7 / GPOS 9 拡張ルックアップ（`Extension`）検証や、温状態の多ワード列読み込み・規則列キャッシュに構造的な削減余地がないかを検証した。

本 ADR では次の五つの候補群（J1〜J5）を `SOFEL_PAIRED_MS=250` のペア計測で順に評価し、温状態の命令数幾何平均の回帰を伴わず冷状態の構造的改善が得られた J1 のみを採用して他案を撤回した。

## 調査した事項

各候補は `impl/adr0481` 上で単独または J1 の上へ累積適用してペア計測を行った。

1. **J1（採用）: `Extension`（GSUB 7 / GPOS 9）の `check_ext_chunks` 静的ディスパッチと `local_rem` レジスタ保持**
   [ADR 0480](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md) では非拡張ルックアップのみを `check_chunks::<POSITIONING, TY>` へ分離していたため、GSUB 7 / GPOS 9 の `Extension` 経路には動的 `subtable_body` ディスパッチと `&mut usize` 越しの予算読み書きが残っていた。
   そこで [lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L693-L774) に `ExtHeader`、`ext_header_type`、および `#[inline(never)] check_ext_chunks<const POSITIONING: bool, const CUR: u16>` を新設した。
   [lookup_bytes](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L828-L858) の `ty == extension` 分岐では先頭サブテーブルのヘッダを先に読み、先頭が `null`（`off == 0`）、`fmt != 1`（センチネル `0`）、または未知型なら `subtable_body_const` を呼ばず後続ヘッダ一致のみを検査する。
   既知の内部型 `CUR` については `check_ext_chunks::<POSITIONING, CUR>` へ静的ディスパッチして予算を `local_rem` でレジスタ保持しつつ、型不一致やヘッダ不正時の `rest` 走査による `*rem = saved` 復元を厳密に維持した。
   初回ペア計測（ロードアベレージ `17.99 -> 31.00`、1 分値のみ記録）の対 [ADR 0480](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md) 結果は `ALL cyc_d=1.0055`（`ins_d=0.9951`）、`WARM cyc_d=1.0149`（`ins_d=0.9999`）、`COLD cyc_d=0.9958`（`ins_d=0.9901`）であった。
   さらに全候補選定後に clean な最終ペア計測（ロードアベレージ `26.54 21.63 25.54 -> 17.43 20.64 24.79`）を実施した結果、対 [ADR 0480](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md) で `ALL cyc_d=0.9973`（`ins_d=0.9948`）、`WARM cyc_d=1.0065`（`ins_d=1.0000`）、`COLD cyc_d=0.9878`（`ins_d=0.9895`）となり、`Gulzar-Regular first shaping fa-words.txt`（`ins_d=0.9344`、`cyc_d=0.9516`）、`Gulzar-Regular first shaping fa-thelittleprince.txt`（`ins_d=0.9709`、`cyc_d=0.9838`）、`NotoNastaliqUrdu-Regular first shaping fa-words.txt`（`ins_d=0.9852`、`cyc_d=1.0015`）、`extra/myanmar first`（`ins_d=0.9878`、`cyc_d=0.9856`）、`extra/balinese first`（`ins_d=0.9892`、`cyc_d=0.9787`）、`extra/source-serif first`（`ins_d=0.9921`、`cyc_d=0.9954`）、および `Amiri-Regular first`（`ins_d=0.9924`、`cyc_d=0.9729`）が改善し、温状態命令数比 `1.0000` を保ったため採用した。

2. **J2(a+c)（不採用、撤回済み）: 冷 `SequenceContext` fmt 3 長さ足切りと `apply_cold_gpos_lookup` 単一サブテーブル直行**
   J1 の上へ、`!TRACK_UNSAFE` 時の `SequenceContext` fmt 3 の `glyph_count > cps.len()` 足切り（J2a）と `apply_cold_gpos_lookup` の `num_subtables == 1` 時 `ColdScratch` 退避省略（J2c）を重ねた。
   対 J1 ペア計測（ロードアベレージ `15.13 -> 16.56`、1 分値のみ記録）では `ALL cyc_d=1.0048`（`ins_d=1.0001`）、`WARM cyc_d=1.0102`（`ins_d=1.0001`）、`COLD cyc_d=0.9992`（`ins_d=1.0002`）となり、`extra/hebrew first`（`ins_d=0.9944`）や `SourceSerifVariable-Roman first`（`ins_d=0.9956`）の微減に対し `Amiri-Regular first`（`ins_d=1.0033`）、`extra/source-han first`（`ins_d=1.0028`）、`extra/khmer first`（`ins_d=1.0026`）、および `extra/devanagari first`（`ins_d=1.0026`）が微増して冷状態命令数が悪化したため撤回した。

3. **J2(b)（不採用、撤回済み）: 冷状態ヒット時の既読 `Coverage` とスライス境界の引き継ぎ**
   `apply_cold_*_lookup` がヒット時にだけ一次 `Coverage` とサブテーブル境界を撤回済み試作型 `PrimaryCoverage` 経由で引き継ぐ案を J1 の上へ載せて測定した。
   対 J1 ペア計測（ロードアベレージ未記録）では `ALL cyc_d=1.0072`（`ins_d=1.0018`）、`WARM cyc_d=1.0090`（`ins_d=1.0001`）、`COLD cyc_d=1.0053`（`ins_d=1.0037`）と悪化し、`extra/balinese first`（`ins_d=1.0142`）、`Amiri-Regular first`（`ins_d=1.0114`）、`extra/source-han first`（`ins_d=1.0113`）、および `Gulzar-Regular first shaping fa-words.txt`（`ins_d=1.0113`）のミス側で戻り値コピーが増えたため撤回した。

4. **J3（不採用、撤回済み）: `apply_present_inner` の `load_column` 遅延と単一アクティブビット時 `column_word` 温存**
   `load_column` を `entry.digest_second.may_intersect` 通過後まで遅らせ、`lc.column_word != w && (stage_bits & after & present) == 0` のときに `apply_string::<TRACK_UNSAFE, false>`（`USE_PRESENT = false`、J3）、または遅延のみ（J3a）、または `TABLE == GSUB` 限定かつ `apply_string::<TRACK_UNSAFE, true>`（J3b）の三案を J1 の上へ載せて測定した。
   J3（ロードアベレージ `11.36 21.52 24.37 -> 23.89 21.62 23.92`）は `NotoNastaliqUrdu-Regular shaping fa-thelittleprince.txt`（`ins_d=0.9668`、`cyc_d=0.9228`）と `extra/devanagari shaping`（`ins_d=0.9781`）が改善した一方、`apply_string` 二重化と `digest.may_have` 偽陽性により `Gulzar-Regular shaping fa-words.txt`（`ins_d=1.0230`、`cyc_d=1.1214`）と `fa-thelittleprince.txt`（`ins_d=1.0163`、`cyc_d=1.1020`）が急悪化し、`ALL cyc_d=1.0010`（`ins_d=0.9999`）に留まった。
   J3a（ロードアベレージ `13.18 18.57 22.35 -> 8.65 15.61 20.83`）は `ALL cyc_d=1.0003`（`ins_d=1.0008`）、`WARM ins_d=1.0014` と利益が消滅し、J3b（ロードアベレージ `30.27 21.01 22.20 -> 33.25 25.67 23.87`）は長バッファの非列走査増と `GPOS` 非対象化により `ALL cyc_d=1.0021`（`ins_d=1.0023`、`Gulzar-Regular shaping fa-thelittleprince.txt ins_d=1.0272`）へ悪化したため、全三案とも撤回した。

5. **J4（不採用、撤回済み）: `apply_by_rules` / `apply_packed_chain_units` の単発規則直行と `PackedChainCache` バイパス**
   `apply_by_rules` で `list.len == 1` のときに `masks` ごと省略する J4a、`list.side_mask != 0` を残したまま `list.len == 1` と単一生存規則（生存ビット集合の `bits == 0 && words == 0`）を `apply_one_unit` へ直行させる J4b、および `apply_packed_chain_units` 内で `bits == 0 && words == 0` 時のみ既存 `apply_units_tail` へ流す J4c の三案を J1 上で測定した。
   J4a（ロードアベレージ `45.29 35.37 28.17 -> 34.33 32.29 27.67`）は `side_mask` 早期棄却の喪失により `Amiri-Regular shaping fa-thelittleprince.txt` が `+19.01%`（`ins_d=1.1901`、`cyc_d=1.2248`）へ激増し、`ALL cyc_d=1.0241`（`ins_d=1.0089`）で即却下となった。
   J4b（ロードアベレージ `30.38 32.28 28.38 -> 33.04 31.67 28.60`）は `extra/khmer shaping`（`ins_d=0.9862`）が改善した一方、`apply_one_unit` 複製により `ALL cyc_d=1.0021`（`ins_d=1.0005`、`COLD ins_d=1.0015`、`Gulzar-Regular shaping fa-thelittleprince.txt ins_d=1.0079`）と全体悪化した。
   J4c（ロードアベレージ `76.03 44.87 33.95 -> 21.46 34.78 31.24`）は `NotoNastaliqUrdu-Regular shaping` が `ins_d=0.9984` へ微減したのみで `ALL cyc_d=1.0146`（`ins_d=1.0002`）となり効果が見込めないため全三案を撤回した。

6. **J5（不採用、撤回済み）: 非音節シェーパにおける `SoaColumns::syllables` 遅延確保**
   `SoaColumns::syllables` を `Default`/`Arabic`/`Hebrew`/`Dumber` では空のまま維持し、音節シェーパの `find_syllables` と非ゼロ書き込み時のみ撤回済み試作関数 `ensure_syllables` で確保する案を J1 上で試行した。
   対 J1 ペア計測（開始ロードアベレージ `11.57 26.56 28.46`）では `COLD cyc_d=0.9934`（`ins_d=0.9973`）に対し `WARM cyc_d=1.0026`（`ins_d=0.9999`）へ温状態分岐が逆行したうえ、`Gulzar-Regular` の `fa-words.txt`（`+2.47% ins`、451/10000 行）と `fa-thelittleprince.txt`（50/923 行）で HB との出力不一致（例: 位置配列差分）が生じたため即撤回した。

## 実装すること

採用した J1 について、本番コードは [lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L669-L858) のみを次のとおり変更し、単体テストと統合テスト 3 ファイルを追加する。

- `subtable_body` をテスト専用（`#[cfg(test)]`）へ移し、1 拡張サブテーブルから `(inner_type, Option<(&[u8], u32)>)` を取り出して `off == 0` および `fmt != 1` をセンチネル `0`、`fmt == 1` かつ `inner == 0 || inner == extension` またはヘッダ切詰めを `None` として返す `#[inline(always)] fn ext_header_type` を追加する。
- `#[inline(never)] fn check_ext_chunks<const POSITIONING: bool, const CUR: u16>` を追加し、`let saved = *rem; let mut local_rem = saved;` でレジスタ上に予算を保持しながら先頭 `first_body` と後続 `tail` を `subtable_body_const::<POSITIONING, CUR>` へ静的ディスパッチし、サブテーブル本体失敗時には後続 `tail` / `rest` に型不一致・`null`・`fmt != 1`・またはヘッダ不正（`None`）が含まれるかを走査して含まれれば `*rem = saved`、すべて `CUR` と一致すれば `*rem = local_rem` を書き戻す。
- `lookup_bytes` の `ty == extension` 分岐で `chunks.split_first()` により先頭サブテーブルだけを取り出し、`first_cur == 0 || !known(first_cur, positioning)` なら `subtable_body_const` を呼ばず後続チャンクと `first_cur` の一致（`null` と `fmt != 1` のセンチネル `0` 共有を含む）のみを検査し、既知型は `check_ext_chunks::<POSITIONING, CUR>` の 15 通りへディスパッチする。

## 実装しないこと

- 冷状態命令数を悪化させた J2(a+c) と J2(b)、および `ColdEntry` サイズ拡大は実装しない。
- `Gulzar` の命令数とサイクル数を悪化させた J3 / J3a / J3b（`apply_present_inner` の `load_column` 遅延と `USE_PRESENT = false` 二重化）は実装しない。
- `Amiri` 悪化または全体効果ゼロに留まった J4a / J4b / J4c（`apply_by_rules` / `apply_packed_chain_units` 単発直行）は実装しない。
- `WARM cyc_d` 悪化と HB 不一致を招いた J5（`SoaColumns::syllables` 遅延確保）は実装しない。
- [ADR 0003](0003-crate-layers.md) に反する内部可変性、および本番コードへの `unsafe` コードは導入しない（`adr0481_zero_alloc.rs` の `GlobalAlloc` カウンタのみ `#![allow(unsafe_code)]` を使用する）。

## 不変条件

- I1: [lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L693-L858) の `ext_header_type`、`check_ext_chunks::<POSITIONING, CUR>`、および `lookup_bytes` の拡張ルックアップ静的ディスパッチは、[ADR 0059](0059-layout-sanitizer-diagnostics.md) の I1 および [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) と同一の先頭 `null`/`fmt != 1` 用センチネル `0`、`unknown` 内部型許容、ならびにサブテーブル本体失敗時の `rest` 型不一致・ヘッダ不正検出による大きな予算を含む `*rem = saved` 復元（全一致時は消費済み `local_rem` 保持）と `assess` および温状態再利用バッファ整形でのヒープ確保ゼロを保ち、冷状態・温状態再利用バッファの双方で `ShapePlan::with_eager_lookups()` と同一の整形結果を返す。

## トレードオフ

- `check_ext_chunks::<POSITIONING, CUR>` を 15 通りの `(POSITIONING, CUR)` ごとに `#[inline(never)]` で特殊化するためバイナリ内に 15 本の関数が生成されるが、中身は非拡張経路と共有する `subtable_body_const::<POSITIONING, CUR>` を呼び出すだけであり、`Gulzar-Regular first shaping fa-words.txt` の `-6.56%` 命令数削減と温状態命令数比 `1.0000` 非干渉の両立に対してコード増加はごく小さい。

## 結果

最終採用版（J1 のみ）と [ADR 0480](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md) 基準（`89a2556a`）との `SOFEL_PAIRED_MS=250` ペア計測（ロードアベレージ `26.54 21.63 25.54 -> 17.43 20.64 24.79`）における幾何平均は、サイクル比の対基準変化が全 43 項目 `0.9973`、温状態 22 項目 `1.0065`、冷状態 21 項目 `0.9878` であり、命令数比の対基準変化は全項目 `0.9948`、温状態 `1.0000`、冷状態 `0.9895` であった。
温状態では `Gulzar-Regular shaping fa-words.txt`（`cyc比=1.0748`、`ins比=1.0007`）や `Mplus1p-Regular shaping ja-runs.txt TTB`（`cyc比=1.0337`）などに計測負荷変動由来のサイクル揺れが見られたが、命令数比の幾何平均は `1.0000` である。
なお、J1 初回および不採用案 J2〜J5 の数値は最終 TSV（`adr0481-shape.tsv`）には含まれない中間測定記録である。
対 HB サイクル比の幾何平均は全項目 `0.3495 -> 0.3469`、温状態 `0.4594 -> 0.4591`、冷状態 `0.2624 -> 0.2586` へ、対 HB 命令数比の幾何平均は全項目 `0.3545 -> 0.3526`、温状態 `0.4724 -> 0.4724`、冷状態 `0.2623 -> 0.2596` へそれぞれ移行した。
対 HB サイクル比 `0.50` 超は `16 -> 16` 項目で `<= 0.50` 反転はなかったが、`extra/source-serif first` が `0.5046 -> 0.5028`（`ins_d=0.9921`、`HB_ins=0.4526`）、`extra/balinese first` が `0.6201 -> 0.5966`（`ins_d=0.9892`）、`extra/source-han first TTB` が `0.5825 -> 0.5699`（`ins_d=0.9954`）、`Amiri-Regular first` が `0.6617 -> 0.6472`（`ins_d=0.9924`）へ前進した。

| フォント | 項目 | 0480 cyc | 0481 cyc | cyc比 | 0480 ins | 0481 ins | ins比 | 0480 cyc/HB | 0481 cyc/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6653434 | 6661179 | 1.0012 | 24263869 | 24263856 | 1.0000 | 0.3998 | 0.4030 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 59737 | 59263 | 0.9921 | 323943 | 322441 | 0.9954 | 0.3821 | 0.3797 |
| Roboto-Regular | shaping en-words.txt | 10092692 | 9968586 | 0.9877 | 47818574 | 47818574 | 1.0000 | 0.4480 | 0.4317 |
| Roboto-Regular | first shaping en-words.txt | 20310 | 20046 | 0.9870 | 108198 | 107533 | 0.9939 | 0.1427 | 0.1413 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 95758624 | 95565451 | 0.9980 | 341905189 | 341863533 | 0.9999 | 0.4404 | 0.4360 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13807 | 13671 | 0.9901 | 71053 | 70371 | 0.9904 | 0.3222 | 0.3203 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 42672933 | 41817844 | 0.9800 | 151315993 | 151277444 | 0.9997 | 0.6759 | 0.6569 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 33633 | 33242 | 0.9884 | 186636 | 185341 | 0.9931 | 0.2566 | 0.2524 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 55826317 | 54800236 | 0.9816 | 206526389 | 206245288 | 0.9986 | 0.4143 | 0.4041 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 77430 | 75330 | 0.9729 | 410386 | 407259 | 0.9924 | 0.6617 | 0.6472 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 126069514 | 127711765 | 1.0130 | 472823346 | 472910062 | 1.0002 | 0.6258 | 0.6284 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 163309 | 162165 | 0.9930 | 833044 | 825343 | 0.9908 | 0.0293 | 0.0293 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 153971596 | 155399691 | 1.0093 | 485555983 | 485751804 | 1.0004 | 0.6810 | 0.6790 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 100075 | 100226 | 1.0015 | 535010 | 527082 | 0.9852 | 0.0181 | 0.0181 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 431357023 | 442226839 | 1.0252 | 1812457459 | 1811940132 | 0.9997 | 0.1678 | 0.1715 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2067066 | 2033644 | 0.9838 | 9615992 | 9336139 | 0.9709 | 0.4567 | 0.4419 |
| Gulzar-Regular | shaping fa-words.txt | 313703312 | 337155987 | 1.0748 | 1024781931 | 1025546710 | 1.0007 | 0.1639 | 0.1774 |
| Gulzar-Regular | first shaping fa-words.txt | 808124 | 769004 | 0.9516 | 4401112 | 4112481 | 0.9344 | 0.1987 | 0.1865 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1285590216 | 1289207520 | 1.0028 | 6748233001 | 6746306743 | 0.9997 | 0.2302 | 0.2386 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9505630 | 9387062 | 0.9875 | 43549236 | 43270682 | 0.9936 | 0.4818 | 0.4758 |
| Mplus1p-Regular | shaping ja-runs.txt | 20424490 | 20453397 | 1.0014 | 105389992 | 105389917 | 1.0000 | 0.4815 | 0.4608 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11549 | 11561 | 1.0010 | 64236 | 64114 | 0.9981 | 0.2811 | 0.2810 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 24132400 | 24945758 | 1.0337 | 119240305 | 119259096 | 1.0002 | 0.4242 | 0.4154 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 10964 | 10919 | 0.9959 | 61099 | 60977 | 0.9980 | 0.4752 | 0.4752 |
| extra/arabic | shaping role-default-und | 2539 | 2550 | 1.0043 | 15436 | 15436 | 1.0000 | 0.8444 | 0.8399 |
| extra/arabic | first shaping role-default-und | 31568 | 31692 | 1.0039 | 180036 | 179775 | 0.9986 | 0.6136 | 0.6063 |
| extra/devanagari | shaping role-default-und | 2997 | 3075 | 1.0260 | 16199 | 16200 | 1.0001 | 0.8619 | 0.8968 |
| extra/devanagari | first shaping role-default-und | 75663 | 74676 | 0.9870 | 426884 | 424689 | 0.9949 | 0.0297 | 0.0295 |
| extra/khmer | shaping role-default-und | 1460 | 1457 | 0.9979 | 8112 | 8112 | 1.0000 | 0.7632 | 0.7549 |
| extra/khmer | first shaping role-default-und | 27780 | 27512 | 0.9904 | 164925 | 164267 | 0.9960 | 0.4604 | 0.4536 |
| extra/myanmar | shaping role-default-und | 2322 | 2329 | 1.0030 | 13740 | 13740 | 1.0000 | 0.7011 | 0.7090 |
| extra/myanmar | first shaping role-default-und | 59324 | 58471 | 0.9856 | 332314 | 328263 | 0.9878 | 0.4193 | 0.4113 |
| extra/balinese | shaping role-default-und | 2144 | 2124 | 0.9907 | 11841 | 11841 | 1.0000 | 0.1478 | 0.1449 |
| extra/balinese | first shaping role-default-und | 74944 | 73350 | 0.9787 | 400880 | 396531 | 0.9892 | 0.6201 | 0.5966 |
| extra/hebrew | shaping role-default-und | 1881 | 1902 | 1.0112 | 11326 | 11326 | 1.0000 | 0.7251 | 0.7424 |
| extra/hebrew | first shaping role-default-und | 15185 | 14889 | 0.9805 | 81790 | 81438 | 0.9957 | 0.5667 | 0.5548 |
| extra/source-serif | shaping role-default-und | 902 | 903 | 1.0011 | 5346 | 5346 | 1.0000 | 0.6415 | 0.6492 |
| extra/source-serif | first shaping role-default-und | 29901 | 29764 | 0.9954 | 155042 | 153812 | 0.9921 | 0.5046 | 0.5028 |
| extra/source-han | shaping role-default-und TTB | 323 | 324 | 1.0031 | 2211 | 2211 | 1.0000 | 0.4330 | 0.4138 |
| extra/source-han | first shaping role-default-und TTB | 41124 | 40428 | 0.9831 | 237921 | 236838 | 0.9954 | 0.5825 | 0.5699 |
| extra/amstelvar | shaping role-default-und | 585 | 584 | 0.9983 | 3475 | 3475 | 1.0000 | 0.6087 | 0.6083 |
| extra/amstelvar | first shaping role-default-und | 5734 | 5706 | 0.9951 | 30355 | 30227 | 0.9958 | 0.1879 | 0.1879 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 105405950 | 105677748 | 1.0026 | 373477299 | 373438114 | 0.9999 | 0.4305 | 0.4312 |

## テスト設計

- [lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L1352-L1550) の `adr0481_tests::adr0481_i1_extension_large_budget_rem_restore_and_sentinel` で、十分な予算（`1_000_000`）のもとで `check_ext_chunks` の `first_body` 失敗時と後続 `tail` 失敗時の双方について、残余サブテーブルに型不一致・`null`・`fmt != 1`・または再帰拡張型がある場合の `*rem = saved` 復元と全一致時の消費済み `local_rem` 保持、さらに先頭 `null`・`fmt != 1`・未知内部型のセンチネル照合を直接検証する。
- [adr0481_sanitizer.rs](../../crates/sofel-read/tests/adr0481_sanitizer.rs) の `adr0481_i1_extension_sentinel_and_large_budget_rollback` で、`assess` 経路の GSUB 7 センチネル共有と不一致棄却、および GPOS 1.2 の狭い `LookupList` で拡張型不一致が返り広い `LookupList` が受理される挙動を検証する（大予算での `*rem = saved` 復元の直接検証は上記の単体テストが担う）。
- [adr0481_extension_parity.rs](../../crates/sofel-shape/tests/adr0481_extension_parity.rs) の `adr0481_i1_extension_cold_and_warm_buffer_eager_parity` で GSUB 7 / GPOS 9 拡張ルックアップを含むフォントの冷状態および温状態再利用バッファでの `ShapePlan::with_eager_lookups()` 一致を検証し、[adr0481_zero_alloc.rs](../../crates/sofel-shape/tests/adr0481_zero_alloc.rs) の `adr0481_i1_extension_warm_reused_buffer_zero_alloc` で `assess` と温状態再利用バッファ整形がヒープ確保 0 回であることを `GlobalAlloc` カウンタで検証する。

## 受けいれ条件

- A1: [lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs)、[adr0481_sanitizer.rs](../../crates/sofel-read/tests/adr0481_sanitizer.rs)、[adr0481_extension_parity.rs](../../crates/sofel-shape/tests/adr0481_extension_parity.rs)、および [adr0481_zero_alloc.rs](../../crates/sofel-shape/tests/adr0481_zero_alloc.rs) の I1 テスト群が合格し、`sofel-read` と `sofel-shape` の既存テストおよび `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HB と完全一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`）が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0464: 冷経路 `LazyLayoutCache` 確保と GDEF 展開の遅延、単一走査 `FontTables`、および単一走査 `EXTENSION` 検証](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
- [ADR 0477: レイアウト検証の局所レジスタ `rem` 貫通および計画遅延候補の選別](0477-local-register-budget-in-layout-sanitizer.md)
- [ADR 0479: 正規化遅延出力、合成ビット判定、既定 LTR 融合、および短縮整形拡張](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md)
- [ADR 0480: 冷経路閾値調整、文脈先行足切り、計画構築の非確保化、および検証分離](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md)
