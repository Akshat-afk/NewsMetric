# The engine

Everything NewsMetric does, in Rust: it reads the feeds, translates, groups and scores the news, learns, and serves the website. The phone apps carry the same code.

```bash
cargo run --release -- serve
```

```bash
cargo test --release
```

The first run of either downloads a language model of 90 MB. Set `NEWSMETRIC_MODELS` to keep the models somewhere else than `~/.cache/newsmetric`. `cargo build` also downloads ONNX Runtime, which ends up inside the program.

| Where | What |
| --- | --- |
| `rules.json` | The words, weights and countries the ranking goes by. Change them here |
| `sources.json` | The outlets and their feeds |
| `data/` | 270 events with ratings, to check the ranking against |
| `src/pipeline.rs` | One refresh from start to end. Start reading here |
| `src/web.rs`, `src/api.rs` | The website, and its answers. The pages in `newsmetric/static` are built into the program |
| `src/phone.rs` | What the phone apps call |
| `phone.sh`, `shrink_model.py` | Build the engine and its small language model for [the phone apps](../docs/APP.md) |

`tests/expected.json` holds the score of every rated event, so that no change goes unnoticed. After changing a rule on purpose, write it anew and look at the difference:

```bash
UPDATE=1 cargo test --release --test labelled
```
