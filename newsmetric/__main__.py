"""Command line: serve, refresh, rank, evaluate, votes, history, track, restore."""

import argparse
import logging
import sys


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(prog="newsmetric", description="Ranks the day's news by how much it matters.")
    commands = parser.add_subparsers(dest="command", required=True)
    serve = commands.add_parser("serve", help="run the website and keep it up to date")
    serve.add_argument("--host", default="127.0.0.1")
    serve.add_argument("--port", type=int, default=8000)
    commands.add_parser("refresh", help="fetch the feeds and update the digest once")
    rank = commands.add_parser("rank", help="rank a CSV of articles")
    rank.add_argument("input")
    rank.add_argument("-o", "--output", default="ranked.csv")
    check = commands.add_parser("evaluate", help="check the ranking against labelled events")
    check.add_argument("--labels", help="your own labels file, same format as data/reference_events.json")
    commands.add_parser("votes", help="show what readers voted up and down")
    commands.add_parser("history", help="show every version of the ranking and its evidence")
    commands.add_parser("track", help="show how many top stories still mattered a week later")
    restore = commands.add_parser("restore", help="go back to an earlier version of the ranking")
    restore.add_argument("version", type=int, help="1 is the ranking before it learned anything")
    args = parser.parse_args(argv)
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    logging.getLogger("httpx").setLevel(logging.WARNING)

    if args.command == "serve":
        import uvicorn

        from .web import create_app
        uvicorn.run(create_app(), host=args.host, port=args.port)
    elif args.command == "refresh":
        from .pipeline import refresh
        from .store import Store
        from .web import default_db
        try:
            digest = refresh(Store(default_db()))
        except RuntimeError as error:
            print(error, file=sys.stderr)
            return 1
        for number, story in enumerate(digest["stories"][:10], 1):
            print(f"{number:2}. {story['score']:5.1f}  {story['title']}")
    elif args.command == "rank":
        from .rank_csv import rank_csv
        try:
            ranked = rank_csv(args.input)
        except (OSError, ValueError) as error:
            print(error, file=sys.stderr)
            return 1
        ranked.to_csv(args.output, index=False)
        print(ranked.drop_duplicates("Event")[["Score", "Topic", "Heading"]].head(10).to_string(index=False))
        print(f"\nSaved {len(ranked)} articles to {args.output}")
    elif args.command == "evaluate":
        from .evaluate import evaluate, evaluate_fields
        reports = {"world ranking": evaluate(args.labels)}
        if not args.labels:
            reports["within topics"] = evaluate_fields()
        for title, report in reports.items():
            for split in ("tune", "held_out"):
                print(f"{title}, {split}")
                for name, value in report[split].items():
                    print(f"  {name.replace('_', ' ')}: {value}")
    elif args.command == "votes":
        from .store import Store
        from .web import default_db
        for title, score, higher, lower in Store(default_db()).votes():
            print(f"higher {higher:3}  lower {lower:3}  score {score:5.1f}  {title}")
    elif args.command == "track":
        from .hindsight import track_record
        from .store import Store
        from .web import default_db
        record = track_record(Store(default_db()).judged_scores())
        if not record["days"]:
            print("No day has been judged yet. That takes 8 days, with the app running on most of them.")
        else:
            print(f"Over {record['judged']} days, {record['top']} of our top 10 lasted. Top 10 by outlets: {record['most_outlets']}. Any 10: {record['all']}.")
        for day in record["days"]:
            print(f"  {day['day']}: ours {day['top']}, by outlets {day['most_outlets']}, any 10 {day['all']}"
                  + (f"; missed: {day['missed']}" if day["missed"] else ""))
    elif args.command in ("history", "restore"):
        from .store import Store
        from .web import default_db
        store = Store(default_db())
        if args.command == "restore":
            try:
                store.restore(args.version)
            except ValueError as error:
                print(error, file=sys.stderr)
                return 1
        history = store.history()
        print(f"Live: version {history['active']['version']} ({history['active']['why']}). "
              f"Learning from {history['examples']['events']} events.")
        for attempt in history["attempts"]:
            e = attempt["evidence"]
            failed = [name for name, passed in attempt["gates"].items() if not passed]
            print(f"  version {attempt['version']}: {'accepted' if attempt['accepted'] else 'rejected'}, newsroom accuracy "
                  f"{e['newsroom_before']:.3f} to {e['newsroom_after']:.3f} on {e['test_events']} events"
                  + (f"; failed: {', '.join(failed)}" if failed else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())
