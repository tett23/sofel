# ADR 0294: 検証済み FT charmap を face の準備状態へ保持する試行

Status: proposed

## 文脈

FT互換メトリクスのnominal callbackで繰り返すcharmap構築を、faceごとの準備へ移す試行を行う。
[root ADR 0289](0289-experiment-opt-in-ft-metrics.md) の適用集合とメトリクス契約を維持する。
計測プロファイルでは `check_groups` がトップスタック426標本、`ft_charmaps` が27標本だった。
総標本928に対する割合は45.91%と2.91%だが、全標本が本変更で除去できるとは見積もらない。

## 調査した事項

現在のnominal callbackは文字ごとに `Font::ft_charmap_glyph(provider.charmap, cp)` を呼ぶ。
このAPIは内部の `ft_charmap_lookup` でcharmapを作り、`build_cmaps_up_to` が対象までのsubtableを検証する。
同じcallbackの反復でもgroupの検査と一時Vec構築を繰り返す。
`FtMetrics32::for_font` も `ft_charmaps` で選択を行うので、face準備状態へ選択結果とlookupを保持する余地がある。

既存の `ft_charmap_glyph` はraw char_indexを取得した後、glyph0とFT faceのglyph数以上を除く。
FT faceのglyph数は常にmaxpとは限らず、CFFやVARCで分岐する。
既存のprivate LookupはFT用のsubtable読み取りを使うため、OT用の `glyph_hb` で置き換えない。

## 実装すること

既存 `ft_charmap_lookup` の構築処理を再利用する安全な準備済みhandleを追加する。
概念型は `FtPreparedCharmap<'a> { lookup: Lookup<'a>, num_glyphs: u32 }` とし、フィールドを非公開にする。
`Font::prepare_ft_charmap(index)` は既存と同じ `InvalidCharmap` 条件でhandleを返す。
handleの `glyph(code)` は既存と同じraw lookupとglyph0、glyph上限の処理を行う。
既存APIの署名と振る舞いは維持する。

研究ハーネスのface準備状態へ、同じ選択規則で得たindexとhandleを保持する。
`FtMetrics32::for_font` の適用判定と選択を一度行い、nominal callbackはhandleだけで検索する。
callbackのscalarとbatchは同じglyph結果と成功条件を返す。
同じblobの別face、別index、別charmapは独立した準備状態とする。

handleの寿命は元のimmutableフォントデータに結びつける。
fontポインターの値だけでグローバルcacheを引かず、face所有者がhandleを所有する。
登録削除やcharmap変更時はhandleを破棄して再準備する。
borrowされたsubtableに加えてowned lookupを持つ場合も、所有領域と破棄責任をhandleへ閉じ込める。
既存callbackのSend/Sync要件を満たすことをコンパイル時に確認する。

## 正確性の境界

FTの検証とcharmap選択は省かず、準備時に実行する。
壊れたsubtable、重複offset、cmapとDMAPの順序、選択不能なformat14/15の扱いを維持する。
現在の適用集合ではCmapのformat4/12/13を使い、他形式へ適用を広げない。
一般APIで他のlookup形式を受け付ける場合も、既存APIとの全結果照合を必要とする。

glyph0はNone、glyphがFT faceの上限以上でもNoneとする。
raw glyphを上限で丸めたりOTの生glyphをそのまま返したりしない。
選択済みindexだけを保存して毎回全一覧を再構築する経路も残さない。

## 計測条件

対照と試行のeligible入力集合を完全に固定する。
前回のstrict集合は100字5行、1000字40行、10000字440行であり、除外理由も含めて同じ集合で比較する。
非計時診断で全callbackと全glyph位置、全行画像を照合し、集合が変わった場合は独立試行として扱う。

coldは空のface準備状態から開始し、charmap選択、検証、handle作成の費用を含める。
warmは両エンジンで同じ事前runを実行したface準備状態を使う。
HarfBuzz/FreeType側のfaceとcharmap準備範囲を対照から変更しない。
準備を外へ移した分と検索を速くした分を分け、cold全体、準備単独、warmを併記する。

## 実装しないこと

FT互換advance、extents、kerning、HB ppem、raster、配置規則を変更しない。
コードポイントからglyphへの結果cacheを追加せず、参照FTの値をsofel処理へ渡さない。
準備費を除いた値でcoldの達成を主張しない。

## 不変条件

- I1: preparedと既存APIのglyph結果およびInvalidCharmapが一致する。
- I2: FT検証、選択順、glyph0とFT glyph上限の扱いを維持する。
- I3: handleは元データの寿命を越えず、別faceまたは別charmapに流用されない。
- I4: 同じeligible集合の全callback、全位置、全画像が対照およびHB FTと一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| format4/12/13、空mapping、glyph0 | 既存と同じ結果になる | I1, I2 |
| glyph上限直前、上限、範囲外raw glyph | FTと同じ除外になる | I1, I2 |
| 切れたgroup、不正offset、重複offset | 検証と選択結果が変わらない | I1, I2 |
| 同blobの別face、charmap切替 | 対応するhandleを使う | I3 |
| strict 5/40/440行 | 全問い合わせと位置と画像が一致する | I4 |

## 受けいれ条件

- A1: prepared charmapと既存FT APIを境界入力で照合し、既存FT charmap適合テストを通す。
- A2: 非計時で全callbackを照合し、eligible集合と除外理由が不変であることを確認する。
- A3: 同一プロセスのHB FT/sofel交互計測を3回以上実行し、cold、準備、warmのサイクル数、命令数、時間を記録する。
- A4: 同じprofile入口で再検証と一覧構築の残存を確認し、保持容量、確保回数、破棄費を記録する。
- A5: 改善、退行、未確認事項をresearchへ追記し、測定をbenchmarksへ保存する。

## テスト設計

`root_adr0294_i1_i2_prepared_lookup_equivalence` で表の入力を既存APIへ照合する。
`root_adr0294_i3_face_lifetime` で寿命とface切替を検査する。
`root_adr0294_i4_fixed_eligible_outputs` で全callbackと全出力を比較する。
診断カウンターとcallback照合は時間計測から除外する。

## トレードオフ

faceごとにhandleの保持量が増えるが、現在の限定Cmap経路は主に借用viewとglyph数を持つ。
他のowned lookup形式は保持容量が異なるため、同じ固定費とは報告しない。
profileの45.91%を除去できても全体2倍を保証せず、同じeligible集合の実測で判断する。

## 参考文献

- [root ADR 0289](0289-experiment-opt-in-ft-metrics.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/ft-metrics-ft_metrics-profile.txt` 24行、398行、402行。
- `.worktrees/hb-ft-2x-ft-metrics/docs/research/2026-12-06-diverse-char-rendering/src/main.rs` 2161行と2315行。
- `crates/sofel-font/src/ft_slot.rs` 326行、607行、642行、744行以降。
