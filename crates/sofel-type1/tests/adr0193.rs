//! AFM `TrackKern` sections (root ADR 0193 I3).

use sofel_type1::afm::{Afm, TrackKern};

const TRACKS: &str = "StartFontMetrics 4.1
StartKernData
StartTrackKern 2
TrackKern -1 6 0.5 72 -2.25
TrackKern 1 8 -1 40 3e1
EndTrackKern
StartKernPairs 1
KPX A V -80
EndKernPairs
EndKernData
EndFontMetrics
";

#[test]
fn adr0193_i3_afm_track_kerns_in_file_order() -> Result<(), sofel_type1::afm::AfmError> {
    let afm = Afm::parse(TRACKS.as_bytes())?;
    let line = |degree, min_point_size, min_kern, max_point_size, max_kern| TrackKern {
        degree,
        min_point_size,
        min_kern,
        max_point_size,
        max_kern,
    };
    assert_eq!(
        afm.track_kerns(),
        [
            line(-1, 6 << 16, 0x8000, 72 << 16, -0x2_4000),
            line(1, 8 << 16, -(1 << 16), 40 << 16, 30 << 16),
        ]
    );
    assert_eq!(afm.kerning(b"A", b"V"), (-80, 0));
    Ok(())
}

#[test]
fn adr0193_i3_malformed_track_kern_fails_the_whole_afm() {
    for (from, to) in [
        ("StartTrackKern 2", "StartTrackKern -1"),
        ("StartTrackKern 2", "StartTrackKern 1"),
        ("StartTrackKern 2", "StartTrackKern 99"),
        ("TrackKern -1 6 0.5 72 -2.25", "TrackKern -1 6 0.5 72"),
        ("EndTrackKern", "StartKernPairs 0"),
    ] {
        let afm = TRACKS.replace(from, to);
        assert!(Afm::parse(afm.as_bytes()).is_err(), "{to}");
    }
}
