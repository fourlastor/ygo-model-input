//! The arrays held to what they were made.
//!
//! `vectors/decisions.json` is written with this crate by the trainer's
//! `tools/model_input_vectors.py`, when the input is changed on purpose:
//! decisions of real duels and a few made by hand, each as a view, with the
//! name, the type, the shape and a digest of the bytes of every array made
//! of it, alone and with all the others in one batch.  What this crate
//! makes of the same views now is compared with it: an input changed by
//! mistake fails here.
//!
//! `vectors/told.json`, written by the same tool, is of views that hold what
//! else a player can tell (`View::told`), for networks trained on it, and is
//! held in the same way.

use serde::Deserialize;
use ygo_model_input::features::Features;
use ygo_model_input::pack::{batch, pack, Array, Data, Packed};
use ygo_model_input::view::View;

/// An array as the vectors tell it: name, type, shape, digest.
type Told = (String, String, Vec<usize>, String);

#[derive(Deserialize)]
struct Decision {
    view: View,
    arrays: Vec<Told>,
}

#[derive(Deserialize)]
struct Vectors {
    cards: Vec<[i64; 8]>,
    decisions: Vec<Decision>,
    batch: Vec<Told>,
}

/// FNV-1a, 64 bits, of an array's bytes as NumPy keeps them.
fn digest(data: &Data) -> String {
    let bytes: Vec<u8> = match data {
        Data::I64(values) => values.iter().flat_map(|value| value.to_le_bytes()).collect(),
        Data::F32(values) => values.iter().flat_map(|value| value.to_le_bytes()).collect(),
        Data::Bool(values) => values.clone(),
    };
    let found = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |found, byte| {
        (found ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{found:016x}")
}

fn told(name: &str, array: &Array) -> Told {
    (name.to_owned(), array.data.kind().to_owned(), array.shape.clone(), digest(&array.data))
}

struct Reference {
    vectors: Vectors,
    features: Features,
}

/// The two files, each with how many decisions it holds at least and whether
/// its views tell what else a player can.
const FILES: [(&str, usize, bool); 2] = [("decisions.json", 100, false), ("told.json", 40, true)];

fn reference(file: &str) -> Reference {
    let path = format!("{}/vectors/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("the vectors are in the repository");
    let vectors: Vectors = serde_json::from_str(&text).expect("the vectors are of this crate's view");
    let features = Features::from_rows(vectors.cards.iter().copied());
    Reference { vectors, features }
}

impl Reference {
    fn packed(&self, view: &View) -> Packed {
        pack(view, &self.features).expect("a decision of the vectors has answers")
    }
}

#[test]
fn every_decision_gives_the_arrays_it_gave() {
    for (file, least, tells) in FILES {
        let reference = reference(file);
        assert!(reference.vectors.decisions.len() > least, "{file}");
        for (index, decision) in reference.vectors.decisions.iter().enumerate() {
            assert_eq!(decision.view.told.is_some(), tells, "{file}, decision {index}");
            let packed = reference.packed(&decision.view);
            let ours: Vec<Told> = packed.arrays.iter().map(|(name, array)| told(name, array)).collect();
            for (mine, theirs) in ours.iter().zip(&decision.arrays) {
                assert_eq!(mine, theirs, "{file}, decision {index}");
            }
            assert_eq!(ours.len(), decision.arrays.len(), "{file}, decision {index}: other arrays");
        }
    }
}

#[test]
fn the_decisions_together_give_the_batch_they_gave() {
    for (file, ..) in FILES {
        let reference = reference(file);
        let packed: Vec<Packed> =
            reference.vectors.decisions.iter().map(|decision| reference.packed(&decision.view)).collect();
        let together = batch(&packed.iter().collect::<Vec<_>>()).expect("the decisions make a batch");
        let ours: Vec<Told> = together.arrays.iter().map(|(name, array)| told(name, array)).collect();
        for (mine, theirs) in ours.iter().zip(&reference.vectors.batch) {
            assert_eq!(mine, theirs, "{file}");
        }
        assert_eq!(ours.len(), reference.vectors.batch.len(), "{file}: other arrays");
    }
}

/// What the tests above rest on: another decision is told apart.
#[test]
fn the_comparison_sees_a_difference() {
    let reference = reference("decisions.json");
    let decision = &reference.vectors.decisions[0];
    let mut later = decision.view.clone();
    later.turn += 1;
    let packed = reference.packed(&later);
    let differing: Vec<&str> = packed
        .arrays
        .iter()
        .zip(&decision.arrays)
        .filter(|((name, array), theirs)| told(name, array) != **theirs)
        .map(|((name, _), _)| name.as_str())
        .collect();
    assert_eq!(differing, ["scalars"]);
}
