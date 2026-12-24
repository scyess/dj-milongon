//! An imported playlist's tracks grouped into tandas and cortinas
//! (milestone 12), by the Phase 2 document's rules, from each track's
//! orchestra: neighbouring tracks of the same orchestra make a tanda; a
//! lone track between two tandas is the cortina; several lone tracks in a
//! row make a tanda anyway, the last of them the cortina before the next
//! tanda. Where the rules say nothing: a lone track at the very start or
//! end is a tanda of its own (the owner's, 2026-12-23: a milonga can't
//! start or end with a cortina); several lone tracks after the last tanda
//! are as several before the first, the other way round: the first of them
//! that tanda's cortina, the rest a tanda (a milonga ending with a cortina
//! and La Cumparsita).
//!
//! Orchestras are compared fuzzily (the owner's choice, made predictable):
//! see [`same_orchestra`].

use icu_normalizer::DecomposingNormalizerBorrowed;

/// A tanda of the playlist's tracks (by their place in it), and the
/// cortina after it, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub tanda: Vec<usize>,
    pub cortina: Option<usize>,
}

/// The tracks' groups, in order, from each track's orchestra (none if not
/// known: such a track is alone). Every track is in one group; only the
/// last group has no place for a cortina after it.
pub fn group(orchestras: &[Option<&str>]) -> Vec<Group> {
    let names: Vec<Option<Vec<String>>> = orchestras.iter().map(|o| o.map(words)).collect();
    let same = |a: usize, b: usize| match (&names[a], &names[b]) {
        (Some(a), Some(b)) => same_words(a, b),
        _ => false,
    };
    // Runs of neighbours of the same orchestra: each track the same as
    // every one in its run, since names alike aren't always alike in turn
    // ("Canaro" is "Francisco Canaro" and "Rafael Canaro", who aren't).
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for index in 0..orchestras.len() {
        match runs.last_mut() {
            Some(run) if run.iter().all(|&each| same(each, index)) => run.push(index),
            _ => runs.push(vec![index]),
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut lone: Vec<usize> = Vec::new();
    for run in runs {
        if run.len() == 1 {
            lone.extend(run);
            continue;
        }
        // A tanda: the lone tracks before it go between it and the last.
        match (groups.last_mut(), lone.len()) {
            (_, 0) => {}
            // At the start: a tanda of its own.
            (None, 1) => groups.push(Group {
                tanda: std::mem::take(&mut lone),
                cortina: None,
            }),
            (Some(before), 1) => before.cortina = lone.pop(),
            // Several: a tanda, the last of them its cortina.
            (_, _) => {
                let cortina = lone.pop();
                groups.push(Group {
                    tanda: std::mem::take(&mut lone),
                    cortina,
                });
            }
        }
        groups.push(Group {
            tanda: run,
            cortina: None,
        });
    }
    // After the last tanda: one is a tanda of its own; of several, the
    // first is that tanda's cortina, the rest a tanda. With no tanda at
    // all: one tanda.
    match (groups.last_mut(), lone.len()) {
        (_, 0) => {}
        (Some(before), 2..) => {
            before.cortina = Some(lone.remove(0));
            groups.push(Group {
                tanda: lone,
                cortina: None,
            });
        }
        _ => groups.push(Group {
            tanda: lone,
            cortina: None,
        }),
    }
    groups
}

/// Words that say nothing of which orchestra it is: "Carlos Di Sarli y su
/// Orquesta Típica" is Di Sarli's.
const FILLER: &[&str] = &[
    "y",
    "e",
    "su",
    "sus",
    "orquesta",
    "orq",
    "tipica",
    "and",
    "his",
    "her",
    "orchestra",
];

/// A name's words, compared: without accents or case, punctuation a space,
/// the filler words left out.
fn words(name: &str) -> Vec<String> {
    let decomposed = DecomposingNormalizerBorrowed::new_nfd().normalize(name);
    let plain: String = decomposed
        .chars()
        // The accents, now apart from their letters.
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    plain
        .split_whitespace()
        .filter(|word| !FILLER.contains(word))
        .map(str::to_owned)
        .collect()
}

/// Whether two orchestras' names are the same one, fuzzily but
/// predictably: without case, accents, punctuation or spaces; every word of
/// the shorter name in the longer, in any order ("Biagi, Rodolfo" =
/// "Rodolfo Biagi y su Orquesta Típica"; "Canaro" = "Francisco Canaro");
/// and about one wrong letter in eight, per word or for the whole name
/// ("Puglise" = "Pugliese", "Disarli" = "Di Sarli"). Close but different
/// names stay apart ("Francisco Canaro", "Francisco Lomuto").
pub fn same_orchestra(a: &str, b: &str) -> bool {
    same_words(&words(a), &words(b))
}

fn same_words(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if close(&a.concat(), &b.concat()) {
        return true;
    }
    let (shorter, longer) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    shorter
        .iter()
        .all(|word| longer.iter().any(|other| close(word, other)))
}

/// The same word, or one wrong letter in eight (none in a shorter word).
fn close(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let longest = a.chars().count().max(b.chars().count());
    distance(a, b) <= longest / 8
}

/// How many letters must change, be added or go to turn `a` into `b`
/// (Levenshtein's distance).
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if ca == *cb {
                diagonal
            } else {
                1 + diagonal.min(above).min(row[j])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orchestras_match_however_their_tags_are_written() {
        let same = [
            ("Osvaldo Pugliese", "osvaldo pugliese"),
            ("Carlos Di Sarli", "Carlos Di Sarli y su Orquesta Típica"),
            ("Di Sarli", "Carlos Di Sarli"),
            ("Biagi, Rodolfo", "Rodolfo Biagi"),
            (
                "Biagi, Rodolfo",
                "Biagi, Rodolfo Y Su Orquesta Típica With Teófilo Ibáñez",
            ),
            ("Canaro", "Francisco Canaro"),
            ("Juan D'Arienzo", "Juan Darienzo"),
            ("Miguel Caló", "Miguel Calo"),
            ("Osvaldo Puglise", "Osvaldo Pugliese"),
            ("Carlos Disarli", "Carlos Di Sarli"),
        ];
        for (a, b) in same {
            assert!(same_orchestra(a, b), "{a} = {b}");
            assert!(same_orchestra(b, a), "{b} = {a}");
        }
        let different = [
            ("Francisco Canaro", "Francisco Lomuto"),
            ("Osvaldo Pugliese", "Osvaldo Fresedo"),
            ("Alfredo De Angelis", "Alfredo Gobbi"),
            ("Edgardo Donato", "Enrique Rodríguez"),
            ("Orquesta Típica Victor", "Orquesta Típica Brunswick"),
            // Nothing to go by.
            ("", ""),
            ("Orquesta Típica", "Orquesta Típica"),
        ];
        for (a, b) in different {
            assert!(!same_orchestra(a, b), "{a} ≠ {b}");
        }
    }

    #[test]
    fn distance_counts_the_letters_changed() {
        assert_eq!(distance("pugliese", "puglise"), 1);
        assert_eq!(distance("canaro", "lomuto"), 5);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("abc", "abc"), 0);
    }

    fn groups(orchestras: &[Option<&str>]) -> Vec<(Vec<usize>, Option<usize>)> {
        (group(orchestras).into_iter())
            .map(|g| (g.tanda, g.cortina))
            .collect()
    }

    const P: Option<&str> = Some("Osvaldo Pugliese");
    const D: Option<&str> = Some("Carlos Di Sarli");
    const C: Option<&str> = Some("Scissor Sisters");
    const X: Option<&str> = Some("The Marcels");

    #[test]
    fn same_orchestras_make_tandas_a_lone_track_between_them_the_cortina() {
        // P P P C D D D: a tanda, its cortina, a tanda.
        assert_eq!(
            groups(&[P, P, P, C, D, D, D]),
            [(vec![0, 1, 2], Some(3)), (vec![4, 5, 6], None)]
        );
        // Two tandas back to back: the slot between them stays empty.
        assert_eq!(
            groups(&[P, P, D, D]),
            [(vec![0, 1], None), (vec![2, 3], None)]
        );
    }

    #[test]
    fn several_lone_tracks_make_a_tanda_the_last_of_them_its_cortina() {
        // P P | D C X | P P: D and C a tanda, X its cortina.
        assert_eq!(
            groups(&[P, P, D, C, X, P, P]),
            [
                (vec![0, 1], None),
                (vec![2, 3], Some(4)),
                (vec![5, 6], None)
            ]
        );
        // At the start too.
        assert_eq!(
            groups(&[C, X, P, P]),
            [(vec![0], Some(1)), (vec![2, 3], None)]
        );
    }

    #[test]
    fn a_lone_track_at_either_end_is_a_tanda_of_its_own() {
        assert_eq!(
            groups(&[C, P, P, X]),
            [(vec![0], None), (vec![1, 2], None), (vec![3], None)]
        );
        // Several after the last tanda: the first its cortina, the rest a
        // tanda (a cortina, then La Cumparsita).
        assert_eq!(
            groups(&[P, P, C, X]),
            [(vec![0, 1], Some(2)), (vec![3], None)]
        );
        assert_eq!(
            groups(&[D, D, C, X, P]),
            [(vec![0, 1], Some(2)), (vec![3, 4], None)]
        );
        // No tanda at all: one.
        assert_eq!(groups(&[C, X, D]), [(vec![0, 1, 2], None)]);
        assert_eq!(groups(&[]), []);
    }

    #[test]
    fn a_tandas_tracks_are_all_the_same_orchestra_not_just_neighbours() {
        let canaro = Some("Canaro");
        let francisco = Some("Francisco Canaro");
        let rafael = Some("Rafael Canaro");
        assert_eq!(
            groups(&[francisco, canaro, rafael, rafael]),
            [(vec![0, 1], None), (vec![2, 3], None)]
        );
    }

    #[test]
    fn a_track_whose_orchestra_isnt_known_is_alone() {
        assert_eq!(
            groups(&[P, P, None, None, D, D]),
            [(vec![0, 1], None), (vec![2], Some(3)), (vec![4, 5], None)]
        );
    }
}
