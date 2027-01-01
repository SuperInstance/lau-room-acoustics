use lau_room_acoustics::*;

fn room(dimensions: (f64, f64, f64), absorption: f64) -> AcousticRoom {
    AcousticRoom {
        id: "r".into(),
        dimensions,
        absorption,
        temperature: 20.0,
    }
}

/// Integrates an energy envelope that is 60 dB down at RT60.
#[test]
fn clarity_matches_numeric_integration() {
    for absorption in [0.05, 0.2, 0.7] {
        let r = Reverb {
            room: room((5.0, 4.0, 3.0), absorption),
        };
        let rt60 = 0.161 * 60.0 / (absorption * 94.0);
        let energy = |from: f64, to: f64| {
            let step = (to - from) / 100_000.0;
            (0..100_000)
                .map(|i| 1e-6_f64.powf((from + (i as f64 + 0.5) * step) / rt60) * step)
                .sum::<f64>()
        };
        for (split, got) in [(0.05, r.clarity_c50()), (0.08, r.clarity_c80())] {
            let want = 10.0 * (energy(0.0, split) / energy(split, 3.0 * rt60)).log10();
            assert!((got - want).abs() < 1e-3, "{got} {want}");
        }
        let d50 = energy(0.0, 0.05) / energy(0.0, 3.0 * rt60);
        assert!((r.definition_d50() - d50).abs() < 1e-3);
    }
}

#[test]
fn long_rooms_keep_all_their_modes() {
    let (l, w, h, top) = (40.0, 2.0, 2.5, 200.0);
    let c = 331.3 + 0.606 * 20.0;
    let mut want = 0;
    for x in 0..100 {
        for y in 0..100 {
            for z in 0..100 {
                let f = c / 2.0
                    * ((x as f64 / l).powi(2) + (y as f64 / w).powi(2) + (z as f64 / h).powi(2))
                        .sqrt();
                want += usize::from(x + y + z > 0 && f <= top);
            }
        }
    }
    let got = StandingWave {
        room: room((l, w, h), 0.3),
    }
    .all_modes(top);
    assert_eq!(got.into_iter().flatten().count(), want);
}

#[test]
fn impossible_rooms_give_no_answer() {
    for r in [
        room((5.0, 4.0, 3.0), f64::NAN),
        room((5.0, 4.0, 3.0), 1.5),
        room((5.0, -4.0, 3.0), 0.3),
    ] {
        assert!(Reverb { room: r }.rt60().is_nan());
    }
}

#[test]
fn mode_counts_a_little_apart_are_similar() {
    let engine = |w| RoomAcousticsEngine::new(room((w, 4.0, 3.0), 0.3));
    let diff = engine(5.0).compare(&engine(5.05)).unwrap();
    assert_ne!(diff.mode_count_diff, 0);
    assert!(diff.is_similar(), "{diff:?}");
}

#[test]
fn spectrum_keeps_the_top_bin() {
    let ir = ImpulseResponse {
        samples: vec![1.0, -1.0, 1.0, -1.0],
        sample_rate: 4.0,
    };
    let s = ir.frequency_spectrum();
    assert_eq!(s.len(), 3);
    assert!((s[2] - 1.0).abs() < 1e-12);
}
