"""Command line: serve, refresh, rank, evaluate, votes, history, track, exam, claims, backfill, restore."""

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
    exam = commands.add_parser("exam", help="compare our top 20 with the events Wikipedia's editors listed")
    exam.add_argument("--rival", nargs=3, metavar=("DAY", "NAME", "FILE"),
                      help="add another front page that you copied by hand: a text file with one headline on each line")
    claims = commands.add_parser("claims", help="list the under-reported claims, and say which ones you checked by hand")
    claims.add_argument("--right", nargs="+", default=[], metavar="ID", help="claims you confirmed in another search engine")
    claims.add_argument("--wrong", nargs="+", default=[], metavar="ID", help="claims that turned out to be widely reported")
    fill = commands.add_parser("backfill", help="read GDELT's headline files for the last days, so claims can be checked sooner")
    fill.add_argument("--days", type=int, default=14)
    fill.add_argument("--yes", action="store_true", help="start the download. Without it only the size is shown")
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
    elif args.command == "exam":
        import time
        from pathlib import Path

        from .exam import contact, hold_exams, results
        from .store import Store
        from .web import default_db
        store = Store(default_db())
        if args.rival:
            day, name, path = args.rival
            try:
                time.strptime(day, "%Y-%m-%d")
                titles = [line.strip() for line in Path(path).read_text("utf-8").splitlines() if line.strip()]
            except (OSError, ValueError) as error:
                print(error, file=sys.stderr)
                return 1
            store.save_rival(day, name, titles)
        if contact():
            hold_exams(store, time.time(), every=0)
        else:
            print("Nothing new was read. Wikipedia asks automated readers to say how to reach them: set NEWSMETRIC_CONTACT to an email address or web page.")
        found = results(store.exams())
        print(f"Settled days: {found['settled']}. In our top 20: {found['hits']} of {found['events']}. Anywhere in our ranking: {found['in_app']}.")
        for day in found["days"]:
            print(f"{day['day']}{'' if day['final'] else ' (not settled)'}: {day['hits']} of {day['total']} in our top 20, {day['in_app']} anywhere"
                  + "".join(f"; {name} {r['hits']} in {r['of']} headlines" for name, r in day["rivals"].items()))
            for event in day["events"]:
                print(f"  {event['rank'] or ('low' if event['in_app'] else '-'):>4}  {event['text'][:110]}")
    elif args.command == "claims":
        from .claims import NEEDED, NEEDED_DAYS, NEEDED_RIGHT, hand_check
        from .store import Store
        from .web import default_db
        store = Store(default_db())
        for story, verdict in [*((i, True) for i in args.right), *((i, False) for i in args.wrong)]:
            if not store.judge_claim(story, verdict):
                print(f"There is no claim {story}.", file=sys.stderr)
                return 1
        found = store.claims()
        result = hand_check(found)
        print(f"Checked by hand: {result['checked']} claims from {result['days']} days, {result['right']} right. "
              f"Readers see the list after {NEEDED} claims from {NEEDED_DAYS} days with {NEEDED_RIGHT:.0%} right: {'passed' if result['passed'] else 'not yet'}.")
        for claim in found:
            mark = {None: "to check", True: "right", False: "wrong"}[claim["correct"]]
            print(f"{claim['day']}  {claim['id']}  [{mark}]  {claim['title'][:90]}\n      {claim['reason']}. {claim['separate']} separate reports: "
                  + ", ".join(r["outlet"] for r in claim["reports"]))
    elif args.command == "backfill":
        import time

        from .outside import AVERAGE_BYTES, completeness, expected, read_outside
        from .store import Store
        from .web import default_db
        store, now = Store(default_db()), time.time()
        done = store.outside_files()
        names = [n for n in reversed(expected(now - args.days * 86400, now)) if n not in done]
        print(f"{len(names)} files to read, about {len(names) * AVERAGE_BYTES / 1e9:.1f} GB in all. Only headlines about grave events are kept.")
        if not args.yes:
            print("Nothing was downloaded. Run it again with --yes to start.")
            return 0
        result = read_outside(store, now, names, pause=0.5)
        print(f"Read {result['read']} files, {result['bytes'] / 1e9:.2f} GB. {completeness(store, now):.0%} of the last 14 days is covered.")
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
