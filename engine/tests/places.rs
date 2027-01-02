//! The globe on the pages and the ranking must know the same places.

use std::collections::BTreeSet;

use newsmetric_engine::rules::RULES;
use serde::Deserialize;

type Ring = Vec<f64>;

#[derive(Deserialize)]
struct Country(String, (f64, f64), Vec<Ring>);

fn read<T: serde::de::DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&std::fs::read(format!("../newsmetric/static/{name}")).unwrap()).unwrap()
}

#[test]
fn the_globe_and_the_ranking_know_the_same_places() {
    let world: Vec<Country> = read("world.json");
    let names: BTreeSet<&str> = world.iter().map(|c| c.0.as_str()).filter(|n| !n.is_empty()).collect();
    assert_eq!(names, RULES.countries.iter().map(|c| c.0.as_str()).collect(), "a place the ranking does not know cannot be tapped");
    assert_eq!(world.iter().filter(|c| c.0.is_empty()).count(), 2, "two groups of islands without inhabitants");
    let coasts: Vec<(String, Vec<Ring>)> = read("coasts.json");
    let simple = ["Antarctica", "Tuvalu"]; // these keep their simple shape
    assert_eq!(coasts.iter().map(|c| c.0.as_str()).collect::<BTreeSet<_>>(), names.into_iter().filter(|n| !simple.contains(n)).collect());
    assert!(coasts.iter().flat_map(|c| &c.1).all(|ring| ring.len() >= 6));
}

fn inside(x: f64, y: f64, ring: &Ring) -> bool {
    let points: Vec<(f64, f64)> = ring.chunks_exact(2).map(|p| (p[0], p[1])).collect();
    points.iter().zip(points.iter().cycle().skip(1)).filter(|((a, b), (c, d))| (*b > y) != (*d > y) && x < (c - a) * (y - b) / (d - b) + a).count() % 2 == 1
}

/// The globe turns to that point and rings it. Vietnam's used to lie in Laos.
#[test]
fn the_middle_of_a_country_lies_in_that_country() {
    for Country(name, (x, y), rings) in read::<Vec<Country>>("world.json") {
        let special = ["", "Antarctica", "Fiji"].contains(&name.as_str()) || rings.is_empty();
        assert!(special || rings.iter().any(|r| inside(x * 10.0, y * 10.0, r)), "{name}");
    }
}

#[test]
fn the_globe_has_a_south_pole() {
    let extreme = |ring: &Ring, from: usize, pick: fn(f64, f64) -> f64| ring.iter().skip(from).step_by(2).copied().reduce(pick).unwrap();
    // The mainland goes all the way round. Its islands alone would leave an empty sea at the pole.
    assert!(read::<Vec<Country>>("world.json").iter().flat_map(|c| &c.2).any(|r| extreme(r, 1, f64::max) < -600.0 && extreme(r, 0, f64::max) - extreme(r, 0, f64::min) > 3400.0));
}
