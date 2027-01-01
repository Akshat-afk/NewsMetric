"""Command line: serve, refresh, rank, evaluate, votes."""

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
        from .evaluate import evaluate
        report = evaluate(args.labels)
        for split in ("tune", "held_out"):
            print(split)
            for name, value in report[split].items():
                print(f"  {name.replace('_', ' ')}: {value}")
    elif args.command == "votes":
        from .store import Store
        from .web import default_db
        for title, score, higher, lower in Store(default_db()).votes():
            print(f"higher {higher:3}  lower {lower:3}  score {score:5.1f}  {title}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
