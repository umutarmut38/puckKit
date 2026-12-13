//! Integration tests for the embedded starter packs and their registry entries.

/// Tests of the default build, which compiles every starter pack in.
#[cfg(feature = "packs")]
mod with_starter_packs {
    use puck_client::states;
    use puckkit::pack::{PackRegistry, PackSource};
    use puckkit::packs;

    /// Every starter pack id, in registry order.
    const ALL_EIGHT: [&str; 8] = [
        "cathode",
        "axo-lab",
        "kitsune-9",
        "mino-09",
        "ariadne",
        "corvus-x",
        "onibot",
        "bastet-v2",
    ];

    /// Starter packs that define every standard state, a quirk, and transition bridges.
    const FLAGSHIPS: [&str; 3] = ["cathode", "axo-lab", "kitsune-9"];

    /// The nine recommended standard states.
    const STANDARD_STATES: [&str; 9] = [
        states::SLEEP,
        states::IDLE,
        states::WORKING,
        states::THINKING,
        states::HAPPY,
        states::CELEBRATE,
        states::SAD,
        states::ANGRY,
        states::ERROR,
    ];

    /// Every starter pack decodes, uses 64 px tiles at 12 FPS, and draws visible pixels for all states.
    #[test]
    fn all_eight_starter_packs_decode_have_visible_pixels_and_cover_all_standard_states() {
        assert_eq!(packs::embedded_ids(), &ALL_EIGHT);
        for id in ALL_EIGHT {
            let pack = packs::load_embedded(id).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(pack.id(), id);
            assert_eq!(pack.tile_size(), 64);
            assert_eq!(pack.fps(), 12);
            for state in STANDARD_STATES {
                let clip = pack.resolve_clip(state);
                let meta = pack.clip(clip).unwrap();
                assert!(meta.count > 0);
                for frame_idx in 0..meta.count {
                    let rgba = pack.frame_rgba(clip, frame_idx).unwrap();
                    assert!(
                        rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                        "{id}:{clip}[{frame_idx}] blank"
                    );
                }
            }
        }
    }

    /// Flagship packs define all nine states, a quirk, a petted clip, and the main bridges.
    #[test]
    fn flagships_define_all_nine_states_quirk_petted_and_transitions() {
        for id in FLAGSHIPS {
            let pack = packs::load_embedded(id).unwrap();
            for state in STANDARD_STATES {
                assert!(pack.clip(state).is_some(), "{id} missing clip {state}");
            }
            assert!(pack.manifest().quirk_clip.is_some());
            assert!(pack.manifest().petted_clip.is_some());
            assert!(
                pack.transition_for(states::SLEEP, states::WORKING)
                    .is_some()
            );
            assert!(pack.transition_for(states::IDLE, states::SLEEP).is_some());
            assert!(
                pack.transition_for(states::WORKING, states::ERROR)
                    .is_some()
            );
        }
    }

    /// Registering the embedded packs lists all eight as embedded.
    #[test]
    fn registry_registers_all_embedded_packs() {
        let mut reg = PackRegistry::new();
        packs::register_embedded(&mut reg);
        let list = reg.list();
        assert_eq!(list.len(), 8);
        assert!(
            list.iter()
                .all(|s| matches!(s.source, PackSource::Embedded))
        );
    }

    /// Listings read from the manifests match the summaries of the decoded packs.
    #[test]
    fn registry_listing_matches_the_decoded_packs() {
        let mut reg = PackRegistry::new();
        packs::register_embedded(&mut reg);
        for summary in reg.list() {
            let pack = packs::load_embedded(&summary.id).unwrap();
            assert_eq!(summary, pack.summary(PackSource::Embedded));
        }
    }

    /// Unknown ids fail with `NotFound`, and the default pack is the cathode pack.
    #[test]
    fn unknown_ids_are_not_found_and_the_default_pack_is_cathode() {
        let err = packs::load_embedded("no-such-pack").unwrap_err();
        assert!(matches!(err, puckkit::pack::PackError::NotFound(id) if id == "no-such-pack"));
        assert_eq!(packs::default_pack().unwrap().id(), packs::DEFAULT_PACK_ID);
    }

    /// Embedded packs load through the registry by id.
    #[test]
    fn registry_loads_embedded_packs_by_id() {
        let mut reg = PackRegistry::new();
        packs::register_embedded(&mut reg);
        for id in ALL_EIGHT {
            assert_eq!(reg.load(id).unwrap().id(), id);
        }
    }
}

/// Tests of the `--no-default-features` build, which compiles no starter pack in.
#[cfg(not(any(
    feature = "pack-cathode",
    feature = "pack-axo-lab",
    feature = "pack-kitsune-9",
    feature = "pack-mino-09",
    feature = "pack-ariadne",
    feature = "pack-corvus-x",
    feature = "pack-onibot",
    feature = "pack-bastet-v2",
)))]
mod without_starter_packs {
    use puckkit::pack::{PackError, PackRegistry};
    use puckkit::packs;

    /// No starter pack means no ids, no default id, and a default pack that is not found.
    #[test]
    fn the_empty_build_has_no_embedded_packs_and_no_default() {
        assert!(packs::embedded_ids().is_empty());
        assert_eq!(packs::default_id(), None);
        assert!(
            matches!(packs::default_pack(), Err(PackError::NotFound(id)) if id == packs::DEFAULT_PACK_ID)
        );
        assert!(matches!(
            packs::load_embedded(packs::DEFAULT_PACK_ID),
            Err(PackError::NotFound(_))
        ));
    }

    /// Registering the starter packs of an empty build leaves the registry empty.
    #[test]
    fn registering_the_embedded_packs_adds_nothing() {
        let mut registry = PackRegistry::new();

        packs::register_embedded(&mut registry);

        assert!(registry.list().is_empty());
    }
}

/// Tests of a single-pack feature build (`--no-default-features --features pack-cathode`).
#[cfg(all(
    feature = "pack-cathode",
    not(any(
        feature = "pack-axo-lab",
        feature = "pack-kitsune-9",
        feature = "pack-mino-09",
        feature = "pack-ariadne",
        feature = "pack-corvus-x",
        feature = "pack-onibot",
        feature = "pack-bastet-v2",
    ))
))]
mod single_starter_pack {
    use puckkit::pack::PackError;
    use puckkit::packs;

    /// Enabling only `pack-cathode` embeds solely cathode and selects it as the default pack.
    #[test]
    fn single_pack_build_exposes_only_cathode() {
        assert_eq!(packs::embedded_ids(), &["cathode"]);
        assert_eq!(packs::default_id(), Some("cathode"));
        assert_eq!(packs::default_pack().unwrap().id(), "cathode");
        assert!(matches!(
            packs::load_embedded("axo-lab"),
            Err(PackError::NotFound(id)) if id == "axo-lab"
        ));
    }
}
