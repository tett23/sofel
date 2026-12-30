# root [ADR 0329](../adr/0329-experiment-small-prepared-subset-profile.md): 小さいサブセットの計時経路

固定した root [ADR 0322](../adr/0322-experiment-subset-output-hash-outside-timing.md) の長さモードで、SourceSansPro-Regular.otf と SourceHanSans-Regular_subset.otf の prepared Unicode 10 retain-gids、Roboto-Regular の unprepared 42 glyph retain-gids を各1行に絞った。対照と試行は同一の固定 C 参照を使い、Rust と HarfBuzz の出力を全バイト照合済みの実行体である。測定方法、3組の各値と CPU sample の読み解きは[調査記録](../research/2026-12-30-hb-ft-2x/subset-small-prepared-0329.md)に記した。

`zsh docs/research/2026-12-30-hb-ft-2x/raw/subset-small-0329-measure.zsh` は exit 0、全18 TSVが期待した1行だった。UTC 2026-12-30 09:51:22–09:52:02 に採取し、1/3組を対照→試行、2組を試行→対照とした。root [ADR 0325](../adr/0325-experiment-stacked-native-and-subset.md) の全件計測が同じホストで併走した。[manifest](../research/2026-12-30-hb-ft-2x/raw/subset-small-0329-measure-manifest.tsv)、[集計 TSV](../research/2026-12-30-hb-ft-2x/raw/subset-small-0329-summary.tsv)、[再現スクリプト](../research/2026-12-30-hb-ft-2x/raw/subset-small-0329-one.zsh)を保存した。生の各回は `docs/research/2026-12-30-hb-ft-2x/raw/subset-small-0329-{control,trial}-{sans10,han10,roboto42}-measure-{1,2,3}.tsv` にある。

| 固定対象 | cycles 試行/対照 | instructions 試行/対照 | Rust/HB cycles 対照→試行 |
| --- | ---: | ---: | ---: |
| SourceSans 10 retain | 0.930688 | 0.843718 | 2.123670→1.821646 |
| SourceHan 10 retain | 0.848308 | 0.731202 | 1.834174→1.497908 |
| Roboto 42 retain | 0.738301 | 0.725296 | 1.608662→1.244173 |

数値は各組の比の3組中央値である。SourceSans の elapsed 比は1.895382と cycles 比から乖離し、試行の最初の2組の elapsed は692692.8/1230143.2 nsだったため、この併走区間の wall time は速度判定から外す。試行版の5秒/1ms sample は[SourceSans](../research/2026-12-30-hb-ft-2x/raw/subset-small-0329-trial-sans10-profile-1.txt)、[SourceHan](../research/2026-12-30-hb-ft-2x/raw/subset-small-0329-trial-han10-profile-1.txt)、[Roboto](../research/2026-12-30-hb-ft-2x/raw/subset-small-0329-trial-roboto42-profile-1.txt)にある。top-of-stack は順に `SidMap::add` 817、`cff::create` 1264、`populate_unicodes` 799標本で、次の試行の対象を分けている。今回は診断だけで製品コードを変えていない。
