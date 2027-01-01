from newsmetric.evaluate import evaluate, pair_accuracy
from newsmetric.rank_csv import rank_csv


def test_ranking_beats_counting_outlets_on_labelled_events():
    held_out = evaluate()["held_out"]
    assert held_out["pair_accuracy"] >= 0.85
    assert held_out["pair_accuracy"] > held_out["pair_accuracy_outlet_count_only"] + 0.05


def test_pair_accuracy():
    assert pair_accuracy([3, 2, 1], [2, 1, 0]) == 1
    assert pair_accuracy([1, 1], [1, 0]) == 0.5


def test_rank_csv(tmp_path):
    path = tmp_path / "in.csv"
    path.write_bytes(
        "Article,Date,Heading,NewsType\n"
        "strong>KARACHI: KP beat Punjab by 151 runs.</strongIn the final,5/2/2016,KP win Pakistan Cup,sports\n"
        "Bombs at Brussels airport killed 30 people in Belgium. “Attack”,3/22/2016,Brussels explosions kill 30,business\n"
        "Bombs at Brussels airport killed 30 people in Belgium. “Attack”,3/22/2016,Brussels explosions kill 30,business\n"
        .encode("cp1252"))
    ranked = rank_csv(path)
    assert list(ranked["Heading"]) == ["Brussels explosions kill 30", "KP win Pakistan Cup"]
    assert "“Attack”" in ranked["Article"][0]
    assert ranked["Why"][0].startswith("30 deaths reported")
