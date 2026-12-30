#!/usr/bin/env python3
"""Aggregate total RustDLNA downloads across GitHub Releases, crates.io,
SourceForge, and Microsoft Store into a Shields.io endpoint JSON file.

Uses only the Python 3 standard library.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

GITHUB_REPO = "omwardhanM/RustDLNA"
CRATES_IO_NAME = "rustdlna"
SOURCEFORGE_PROJECT = "rustdlna"
MS_STORE_APP_ID = "9PBBFPNNFBZM"
STATS_START_DATE = "2026-01-01"
DEFAULT_MS_STORE_MANUAL = 25
USER_AGENT = "RustDLNA-DownloadsBadge/1.0 (+https://github.com/omwardhanM/RustDLNA)"

NEXT_LINK_RE = re.compile(r'<([^>]+)>;\s*rel="next"')


def http_get_json(url: str, headers: dict[str, str] | None = None, timeout: int = 20):
    req_headers = {"User-Agent": USER_AGENT, "Accept": "application/json"}
    if headers:
        req_headers.update(headers)
    req = urllib.request.Request(url, headers=req_headers)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        data = json.loads(resp.read().decode("utf-8"))
        return data, dict(resp.headers.items())


def fetch_github_releases_downloads() -> int:
    """Sum download_count across ALL assets of ALL non-draft GitHub releases."""
    headers = {"Accept": "application/vnd.github+json"}
    token = os.environ.get("GITHUB_TOKEN", "").strip()
    if token:
        headers["Authorization"] = f"Bearer {token}"

    total = 0
    url: str | None = f"https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=100"
    seen_urls: set[str] = set()

    while url and url not in seen_urls:
        seen_urls.add(url)
        releases, resp_headers = http_get_json(url, headers=headers)
        if not isinstance(releases, list):
            raise ValueError("Unexpected GitHub releases payload")
        for release in releases:
            if release.get("draft"):
                continue
            for asset in release.get("assets", []):
                total += int(asset.get("download_count", 0))

        link_header = resp_headers.get("Link") or resp_headers.get("link") or ""
        match = NEXT_LINK_RE.search(link_header)
        url = match.group(1) if match else None

    return total


def fetch_crates_io_downloads() -> int:
    data, _ = http_get_json(f"https://crates.io/api/v1/crates/{CRATES_IO_NAME}")
    return int(data["crate"]["downloads"])


def fetch_sourceforge_downloads(end_date: str) -> int:
    query = urllib.parse.urlencode(
        {
            "start_date": STATS_START_DATE,
            "end_date": end_date,
            "os_by_country": "false",
            "period": "monthly",
        }
    )
    url = f"https://sourceforge.net/projects/{SOURCEFORGE_PROJECT}/files/stats/json?{query}"
    data, _ = http_get_json(url)
    if isinstance(data.get("total"), (int, float)):
        return int(data["total"])
    downloads = data.get("downloads", [])
    return sum(int(entry[1]) for entry in downloads if isinstance(entry, list) and len(entry) >= 2)


def fetch_ms_store_downloads(end_date: str) -> tuple[int, str]:
    tenant_id = os.environ.get("AZURE_AD_TENANT_ID", "").strip()
    client_id = os.environ.get("AZURE_AD_APPLICATION_CLIENT_ID", "").strip()
    client_secret = os.environ.get("AZURE_AD_APPLICATION_SECRET", "").strip()

    if tenant_id and client_id and client_secret:
        token_url = f"https://login.microsoftonline.com/{tenant_id}/oauth2/token"
        body = urllib.parse.urlencode(
            {
                "grant_type": "client_credentials",
                "client_id": client_id,
                "client_secret": client_secret,
                "resource": "https://manage.devcenter.microsoft.com",
            }
        ).encode("utf-8")
        req = urllib.request.Request(
            token_url,
            data=body,
            headers={
                "User-Agent": USER_AGENT,
                "Content-Type": "application/x-www-form-urlencoded",
            },
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=20) as resp:
            token_data = json.loads(resp.read().decode("utf-8"))
        access_token = token_data["access_token"]

        query = urllib.parse.urlencode(
            {
                "applicationId": MS_STORE_APP_ID,
                "startDate": STATS_START_DATE,
                "endDate": end_date,
                "aggregationLevel": "month",
                "top": "10000",
            }
        )
        url: str | None = f"https://manage.devcenter.microsoft.com/v1.0/my/analytics/appacquisitions?{query}"
        headers = {"Authorization": f"Bearer {access_token}"}
        total = 0
        seen: set[str] = set()
        while url and url not in seen:
            seen.add(url)
            payload, _ = http_get_json(url, headers=headers)
            for row in payload.get("Value", []):
                total += int(row.get("acquisitionQuantity", 0))
            next_link = payload.get("@nextLink")
            url = next_link if isinstance(next_link, str) and next_link.startswith("https://") else None
        return total, "partner_center_api"

    raw_manual = os.environ.get("MS_STORE_DOWNLOADS_MANUAL", "").strip()
    if raw_manual:
        return int(raw_manual), "manual"
    return DEFAULT_MS_STORE_MANUAL, "manual"


def round_up_to_ten(value: int) -> int:
    if value <= 0:
        return 0
    return math.ceil(value / 10) * 10


def format_badge_message(total: int) -> str:
    rounded = round_up_to_ten(total)
    return f"{rounded:,}+"


def load_previous(path: Path) -> dict:
    if not path.is_file():
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {}


def main() -> int:
    parser = argparse.ArgumentParser(description="Update RustDLNA total downloads badge JSON.")
    parser.add_argument(
        "--output",
        type=Path,
        default=Path(".github/badges/downloads.json"),
        help="Path to write the Shields.io endpoint JSON file.",
    )
    args = parser.parse_args()

    now_utc = dt.datetime.now(dt.timezone.utc)
    end_date = now_utc.strftime("%Y-%m-%d")
    previous = load_previous(args.output)
    prev_breakdown = previous.get("breakdown", {}) if isinstance(previous, dict) else {}

    errors: list[str] = []
    successes = 0

    def resolve_source(key: str, fn):
        nonlocal successes
        try:
            value = fn()
            successes += 1
            return value
        except (urllib.error.URLError, KeyError, ValueError, TimeoutError, json.JSONDecodeError) as exc:
            errors.append(f"{key}: {exc}")
            if key in prev_breakdown:
                print(f"Warning: {key} fetch failed ({exc}); keeping previous value {prev_breakdown[key]}", file=sys.stderr)
                return prev_breakdown[key]
            print(f"Warning: {key} fetch failed ({exc}); no previous value available", file=sys.stderr)
            return None

    gh_downloads = resolve_source("github_releases", fetch_github_releases_downloads)
    crates_downloads = resolve_source("crates_io", fetch_crates_io_downloads)
    sf_downloads = resolve_source("sourceforge", lambda: fetch_sourceforge_downloads(end_date))

    ms_source = str(prev_breakdown.get("microsoft_store_source", "manual"))
    try:
        ms_downloads, ms_source = fetch_ms_store_downloads(end_date)
        successes += 1
    except (urllib.error.URLError, KeyError, ValueError, TimeoutError, json.JSONDecodeError) as exc:
        errors.append(f"microsoft_store: {exc}")
        if "microsoft_store" in prev_breakdown:
            ms_downloads = int(prev_breakdown["microsoft_store"])
            print(f"Warning: microsoft_store fetch failed ({exc}); keeping previous value {ms_downloads}", file=sys.stderr)
        else:
            ms_downloads = DEFAULT_MS_STORE_MANUAL
            ms_source = "manual"
            print(f"Warning: microsoft_store fetch failed ({exc}); falling back to default {ms_downloads}", file=sys.stderr)

    if successes == 0:
        print("Error: all download count sources failed.", file=sys.stderr)
        return 1

    gh_val = int(gh_downloads or 0)
    crates_val = int(crates_downloads or 0)
    sf_val = int(sf_downloads or 0)
    ms_val = int(ms_downloads or 0)

    # Preserve non-zero previous value only if a fetch returned None (never overwrite with missing).
    if gh_downloads is None or crates_downloads is None or sf_downloads is None:
        print(f"Error: incomplete data without previous fallback: {errors}", file=sys.stderr)
        return 1

    total = gh_val + crates_val + sf_val + ms_val
    rounded = round_up_to_ten(total)
    message = format_badge_message(total)

    new_breakdown = {
        "github_releases": gh_val,
        "crates_io": crates_val,
        "sourceforge": sf_val,
        "microsoft_store": ms_val,
        "microsoft_store_source": ms_source,
    }

    # Keep previous file untouched (no noisy timestamp-only commits) if numbers are unchanged.
    if (
        previous.get("total") == total
        and previous.get("message") == message
        and previous.get("breakdown") == new_breakdown
        and previous.get("schemaVersion") == 1
        and previous.get("label") == "Total Downloads"
        and previous.get("color") == "ff5e1f"
    ):
        print(f"Unchanged: {total} ({message}) — {new_breakdown}")
        return 0

    payload = {
        "schemaVersion": 1,
        "label": "Total Downloads",
        "message": message,
        "color": "ff5e1f",
        "cacheSeconds": 3600,
        "updated_at": now_utc.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "total": total,
        "rounded_total": rounded,
        "breakdown": new_breakdown,
    }

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    print(f"Updated {args.output}: {total} ({message}) — {new_breakdown}")
    if errors:
        print(f"Non-fatal warnings: {errors}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
