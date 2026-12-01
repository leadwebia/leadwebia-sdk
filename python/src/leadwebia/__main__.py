"""Command line (reads the key from LEADWEBIA_API_KEY), prints JSON:

    leadwebia me
    leadwebia locations "Austin" --state TX
    leadwebia website-check example.com [--pagespeed]
    leadwebia emails example.com
    leadwebia leads [--search-id 123]
"""
from __future__ import annotations

import argparse
import json
import sys
from typing import Any, List, Optional

from . import __version__
from .client import LeadWebia
from .errors import LeadWebiaError


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="leadwebia", description="LeadWebia API v1 from the command line.")
    parser.add_argument("--version", action="version", version=f"leadwebia {__version__}")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("me", help="plan and credits of your key's account")
    p = sub.add_parser("locations", help="areas (area_id) of a city")
    p.add_argument("city")
    p.add_argument("--country", default="US")
    p.add_argument("--state")
    p = sub.add_parser("website-check", help="CMS, tech stack, SSL (and PageSpeed) of a website")
    p.add_argument("url")
    p.add_argument("--pagespeed", action="store_true")
    p = sub.add_parser("emails", help="emails, phones and socials published on a website")
    p.add_argument("url")
    p = sub.add_parser("leads", help="your latest leads")
    p.add_argument("--search-id", type=int)
    p.add_argument("--limit", type=int, default=25)
    return parser


def _run(client: LeadWebia, args: argparse.Namespace) -> Any:
    if args.command == "me":
        return client.me()
    if args.command == "locations":
        return client.locations(args.city, country=args.country, state=args.state)
    if args.command == "website-check":
        return client.tools.website_check(args.url, include_pagespeed=args.pagespeed)
    if args.command == "emails":
        return client.tools.emails(args.url)
    return client.leads.list(search_id=args.search_id, limit=args.limit)


def main(argv: Optional[List[str]] = None, client: Optional[LeadWebia] = None) -> int:
    args = _parser().parse_args(argv)
    try:
        result = _run(client or LeadWebia(), args)
    except ValueError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    except LeadWebiaError as e:
        print(f"error: {e.code or e.status}: {e}", file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":  # pragma: no cover
    sys.exit(main())
