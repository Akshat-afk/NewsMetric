//! Ranking a CSV, and checking the ranking against rated events.

use newsmetric_engine::csv_file::{rank_table, read_table};
use newsmetric_engine::embed::Meaning;
use newsmetric_engine::evaluate::{evaluate, pair_accuracy};

#[test]
fn a_csv_is_ranked() {
    let text = "Article,Date,Heading,NewsType\n\
        strong>KARACHI: KP beat Punjab by 151 runs.</strongIn the final,5/2/2016,KP win Pakistan Cup,sports\n\
        Bombs at Brussels airport killed 30 people in Belgium. “Attack”,3/22/2016,Brussels explosions kill 30,business\n\
        Bombs at Brussels airport killed 30 people in Belgium. “Attack”,3/22/2016,Brussels explosions kill 30,business\n";
    let ranked = rank_table(read_table(&encoding_rs::WINDOWS_1252.encode(text).0).unwrap(), &mut Meaning::usual()).unwrap();
    let column = |name: &str| ranked.rows.iter().map(|r| r[ranked.column(name).unwrap()].as_str()).collect::<Vec<_>>();
    assert_eq!(column("Heading"), ["Brussels explosions kill 30", "KP win Pakistan Cup"]);
    assert!(column("Article")[0].contains("“Attack”") && column("Article")[1].starts_with("KARACHI: KP beat Punjab by 151 runs. In the final"));
    assert!(column("Why")[0].starts_with("30 deaths reported"));
    assert_eq!(column("ArticlesInEvent"), ["1", "1"]);
    assert!(rank_table(read_table(b"Title\nA\n").unwrap(), &mut Meaning::usual()).is_err());
}

#[test]
fn the_ranking_beats_counting_outlets_on_rated_events() {
    assert_eq!((pair_accuracy(&[(3.0, 2.0), (2.0, 1.0), (1.0, 0.0)]), pair_accuracy(&[(1.0, 1.0), (1.0, 0.0)])), (1.0, 0.5));
    let found = evaluate(None, &mut Meaning::usual()).unwrap();
    let number = |n: usize, key: &str| found[n].1["held_out"][key].as_f64().unwrap();
    assert!(number(0, "pair accuracy") >= 0.85 && number(0, "pair accuracy") > number(0, "pair accuracy outlet count only") + 0.05);
    assert!(number(1, "pair accuracy") > number(1, "pair accuracy outlet count only") && number(1, "pair accuracy") > number(1, "pair accuracy world score"));
}
