//! Command line: serve, refresh, rank, evaluate, votes, history, track, exam, claims, backfill, restore.

// Phones only use the library.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() -> std::process::ExitCode {
    computer::main()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod computer {
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Duration;

    use clap::{Parser, Subcommand};
    use newsmetric_engine::claims::{NEEDED, NEEDED_DAYS, NEEDED_RIGHT, hand_check};
    use newsmetric_engine::csv_file::{rank_table, read_table};
    use newsmetric_engine::embed::{Failure, Meaning};
    use newsmetric_engine::pipeline::Pipeline;
    use newsmetric_engine::settings::Settings;
    use newsmetric_engine::store::Store;
    use newsmetric_engine::text::{first_chars, start_of, stamp};
    use newsmetric_engine::{evaluate, exam, hindsight, outside, unix, web};
    use serde_json::Value;

    /// Ranks the day's news by how much it matters.
    #[derive(Parser)]
    #[command(name = "newsmetric", version)]
    struct Options {
        #[command(subcommand)]
        command: Command,
    }

    #[derive(Subcommand)]
    enum Command {
        /// Run the website and keep it up to date
        Serve {
            #[arg(long, default_value = "127.0.0.1")]
            host: String,
            #[arg(long, default_value_t = 8000)]
            port: u16,
        },
        /// Fetch the feeds and update the digest once
        Refresh,
        /// Rank a CSV of articles
        Rank {
            input: PathBuf,
            #[arg(short, long, default_value = "ranked.csv")]
            output: PathBuf,
        },
        /// Check the ranking against labelled events
        Evaluate {
            /// Your own labels file, same format as engine/data/reference_events.json
            #[arg(long)]
            labels: Option<PathBuf>,
        },
        /// Show what readers voted up and down
        Votes,
        /// Show every version of the ranking and its evidence
        History,
        /// Show how many top stories still mattered a week later
        Track,
        /// Compare our top 20 with the events Wikipedia's editors listed
        Exam {
            /// Add another front page that you copied by hand: a text file with one headline on each line
            #[arg(long, num_args = 3, value_names = ["DAY", "NAME", "FILE"])]
            rival: Option<Vec<String>>,
        },
        /// List the under-reported claims, and say which ones you checked by hand
        Claims {
            /// Claims you confirmed in another search engine
            #[arg(long, num_args = 1.., value_name = "ID", allow_hyphen_values = true)]
            right: Vec<String>,
            /// Claims that turned out to be widely reported
            #[arg(long, num_args = 1.., value_name = "ID", allow_hyphen_values = true)]
            wrong: Vec<String>,
        },
        /// Read GDELT's headline files for the last days, so claims can be checked sooner
        Backfill {
            #[arg(long, default_value_t = 14)]
            days: u32,
            /// Start the download. Without it only the size is shown
            #[arg(long)]
            yes: bool,
        },
        /// Go back to an earlier version of the ranking
        Restore {
            /// 1 is the ranking before it learned anything
            version: i64,
        },
    }

    pub fn main() -> ExitCode {
        match run(Options::parse().command) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        }
    }

    fn database() -> PathBuf {
        std::env::var_os("NEWSMETRIC_DB").filter(|p| !p.is_empty()).unwrap_or_else(|| "var/newsmetric.db".into()).into()
    }

    fn list(value: &Value) -> impl Iterator<Item = &Value> {
        value.as_array().into_iter().flatten()
    }

    fn text(value: &Value) -> &str {
        value.as_str().unwrap_or("")
    }

    fn run(command: Command) -> Result<(), Failure> {
        let open = || Store::open(&database());
        match command {
            Command::Serve { host, port } => {
                let minutes = match std::env::var("NEWSMETRIC_REFRESH_MINUTES") {
                    Ok(text) if !text.trim().is_empty() => text.trim().parse().ok().filter(|m: &f64| m.is_finite() && *m >= 0.0).ok_or("NEWSMETRIC_REFRESH_MINUTES must be a number")?,
                    _ => 30.0,
                };
                web::serve(database(), &host, port, minutes)?;
            }
            Command::Refresh => {
                let mut store = open()?;
                Pipeline::new(Settings::from_env()).refresh(&mut store)?;
                for (n, s) in list(&store.digest()?.unwrap_or_default()["stories"]).take(10).enumerate() {
                    println!("{:2}. {:5.1}  {}", n + 1, s["score"].as_f64().unwrap_or(0.0), text(&s["title"]));
                }
            }
            Command::Rank { input, output } => {
                let content = std::fs::read(&input).map_err(|e| format!("{}: {e}", input.display()))?;
                let ranked = rank_table(read_table(&content)?, &mut Meaning::usual())?;
                let column = |name: &str| ranked.column(name).unwrap_or(0);
                let (event, mut seen) = (column("Event"), vec![]);
                for row in &ranked.rows {
                    if seen.len() < 10 && !seen.contains(&&row[event]) {
                        seen.push(&row[event]);
                        println!("{:>5}  {:12}  {}", row[column("Score")], row[column("Topic")], row[column("Heading")]);
                    }
                }
                ranked.save(&output)?;
                println!("\nSaved {} articles to {}", ranked.rows.len(), output.display());
            }
            Command::Evaluate { labels } => {
                let labels = labels.map(std::fs::read_to_string).transpose()?;
                for (title, report) in evaluate::evaluate(labels.as_deref(), &mut Meaning::usual())? {
                    for (split, numbers) in report.as_object().into_iter().flatten() {
                        println!("{title}, {split}");
                        numbers.as_object().into_iter().flatten().for_each(|(name, value)| println!("  {name}: {value}"));
                    }
                }
            }
            Command::Votes => {
                for (title, score, higher, lower) in open()?.votes()? {
                    println!("higher {higher:3}  lower {lower:3}  score {score:5.1}  {title}");
                }
            }
            Command::Track => track(&hindsight::track_record(&open()?.judged_scores()?)),
            Command::Exam { rival } => exam(&mut open()?, rival)?,
            Command::Claims { right, wrong } => claims(&mut open()?, right, wrong)?,
            Command::Backfill { days, yes } => backfill(&mut open()?, days, yes)?,
            Command::History => history(&open()?)?,
            Command::Restore { version } => {
                let mut store = open()?;
                store.restore(version, unix())?;
                history(&store)?;
            }
        }
        Ok(())
    }

    fn track(record: &Value) {
        if list(&record["days"]).next().is_none() {
            println!("No day has been judged yet. That takes 8 days, with the app running on most of them.");
            return;
        }
        println!("Over {} days, {} of our top 10 lasted. Top 10 by outlets: {}. Any 10: {}.", record["judged"], record["top"], record["most_outlets"], record["all"]);
        for day in list(&record["days"]) {
            let missed = day["missed"].as_str().map_or(String::new(), |m| format!("; missed: {m}"));
            println!("  {}: ours {}, by outlets {}, any 10 {}{missed}", text(&day["day"]), day["top"], day["most_outlets"], day["all"]);
        }
    }

    fn exam(store: &mut Store, rival: Option<Vec<String>>) -> Result<(), Failure> {
        if let Some([day, name, path]) = rival.as_deref() {
            start_of(day).ok_or_else(|| format!("{day} is not a day such as 2027-01-31"))?;
            let titles: Vec<String> = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
            store.save_rival(day, name, &titles)?;
        }
        let settings = Settings::from_env();
        if settings.contact.is_empty() {
            println!("Nothing new was read. Wikipedia asks automated readers to say how to reach them: set NEWSMETRIC_CONTACT to an email address or web page.");
        } else {
            Pipeline::new(settings).exams(store, 0.0)?;
        }
        let found = exam::results(store.exams()?);
        println!("Settled days: {}. In our top 20: {} of {}. Anywhere in our ranking: {}.", found["settled"], found["hits"], found["events"], found["in_app"]);
        for day in list(&found["days"]) {
            let rivals: String = day["rivals"].as_object().into_iter().flatten().map(|(name, r)| format!("; {name} {} in {} headlines", r["hits"], r["of"])).collect();
            println!("{}{}: {} of {} in our top 20, {} anywhere{rivals}", text(&day["day"]), if day["final"] == true { "" } else { " (not settled)" }, day["hits"], day["total"], day["in_app"]);
            for event in list(&day["events"]) {
                let rank = event["rank"].as_i64().map_or_else(|| if event["in_app"] == true { "low".into() } else { "-".into() }, |r| r.to_string());
                println!("  {rank:>4}  {}", first_chars(text(&event["text"]), 110));
            }
        }
        Ok(())
    }

    fn claims(store: &mut Store, right: Vec<String>, wrong: Vec<String>) -> Result<(), Failure> {
        for (story, verdict) in right.iter().map(|i| (i, true)).chain(wrong.iter().map(|i| (i, false))) {
            if !store.judge_claim(story, verdict)? {
                return Err(format!("There is no claim {story}.").into());
            }
        }
        let found = store.claims()?;
        let result = hand_check(&found);
        println!("Checked by hand: {} claims from {} days, {} right. Readers see the list after {NEEDED} claims from {NEEDED_DAYS} days with {:.0}% right: {}.",
                 result.checked, result.days, result.right, 100.0 * NEEDED_RIGHT, if result.passed { "passed" } else { "not yet" });
        for c in &found {
            let mark = match c["correct"].as_bool() { None => "to check", Some(true) => "right", Some(false) => "wrong" };
            println!("{}  {}  [{mark}]  {}", text(&c["day"]), text(&c["id"]), first_chars(text(&c["title"]), 90));
            println!("      {}. {} separate reports: {}", text(&c["reason"]), c["separate"], list(&c["reports"]).map(|r| text(&r["outlet"])).collect::<Vec<_>>().join(", "));
        }
        Ok(())
    }

    fn backfill(store: &mut Store, days: u32, yes: bool) -> Result<(), Failure> {
        let (now, done) = (unix(), store.outside_files()?);
        let files: Vec<f64> = outside::expected(now - f64::from(days) * 86400.0, now).into_iter().rev().filter(|at| !done.contains(&stamp(*at))).collect();
        println!("{} files to read, about {:.1} GB in all. Only headlines about grave events are kept.", files.len(), (files.len() * outside::AVERAGE_BYTES) as f64 / 1e9);
        if !yes {
            println!("Nothing was downloaded. Run it again with --yes to start.");
            return Ok(());
        }
        let result = outside::read_outside(store, now, &files, Duration::from_millis(500), &*Pipeline::new(Settings::from_env()).get)?;
        println!("Read {} files, {:.2} GB. {:.0}% of the last 14 days is covered.", result.read, result.bytes as f64 / 1e9, 100.0 * outside::completeness(store, now)?);
        Ok(())
    }

    fn history(store: &Store) -> Result<(), Failure> {
        let history = store.history()?;
        println!("Live: version {} ({}). Learning from {} events.", history["active"]["version"], text(&history["active"]["why"]), history["examples"]["events"]);
        for attempt in list(&history["attempts"]) {
            let (e, failed) = (&attempt["evidence"], attempt["gates"].as_object().into_iter().flatten().filter(|(_, passed)| **passed != true).map(|(name, _)| name.as_str()).collect::<Vec<_>>());
            let number = |key: &str| e[key].as_f64().unwrap_or(0.0);
            println!("  version {}: {}, newsroom accuracy {:.3} to {:.3} on {} events{}", attempt["version"], if attempt["accepted"] == true { "accepted" } else { "rejected" },
                     number("newsroom_before"), number("newsroom_after"), e["test_events"], if failed.is_empty() { String::new() } else { format!("; failed: {}", failed.join(", ")) });
        }
        Ok(())
    }
}
