#!/usr/bin/env python3
"""Render coupling tables from architecture data at two Git revisions."""
import argparse
from collections import Counter
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
DATA = "crates/iptv-app/tests/app/architecture-data"


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout.rstrip("\n")


def revision(ref):
    return git("rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}")


def load_rows(ref, name, columns, *, required=False, key_columns=None):
    """Read a sorted checked-in list or return None at revisions that predate it."""
    path = f"{DATA}/{name}.tsv"
    if ref is None or isinstance(ref, Path):
        source = ROOT / path if ref is None else ref / f"{name}.tsv"
        content = source.read_text(encoding="utf-8") if source.is_file() else None
    else:
        content = git("show", f"{ref}:{path}") if git("ls-tree", ref, "--", path) else None
    if content is None:
        if required:
            raise ValueError(f"{ref or 'working tree'} has no {name}.tsv")
        return None
    lines = content.splitlines()
    if lines != sorted(set(lines)):
        raise ValueError(f"{name}.tsv must have strictly sorted rows")
    rows = [tuple(line.split("\t")) for line in lines]
    if any(len(row) != columns for row in rows):
        raise ValueError(f"{name}.tsv must have {columns} columns")
    if key_columns is not None and len({row[:key_columns] for row in rows}) != len(rows):
        raise ValueError(f"{name}.tsv must have unique keys")
    return rows


def cell(value):
    return str(value).replace("|", r"\|")


def table(headers, rows):
    return [
        "| " + " | ".join(map(cell, row)) + " |"
        for row in (headers, ["---"] * len(headers), *rows)
    ]


def heading(out, title, headers, rows):
    out.extend(["", f"### {title}", "", *table(headers, rows)])


def counts(ref, name):
    return sum(int(count) for _, count in load_rows(ref, name, 2, required=True, key_columns=1))


def render(ref, label, *, required=False):
    out = [f"## {label}", ""]
    needs = load_rows(ref, "converted-store-needs", 3, required=required, key_columns=2)
    if needs is None:
        return out + ["This revision predates the architecture data files."]
    stores = load_rows(ref, "converted-stores", 4, required=True, key_columns=1)
    roots = load_rows(ref, "root-file-limits", 4, required=True, key_columns=1)
    edges = load_rows(ref, "store-root-operation-edges", 2, required=True)
    lateral = load_rows(ref, "cross-screen-imports", 2, required=True)
    windows = load_rows(ref, "window-stores-outside-shell-and-root", 1, required=True)
    consumers = Counter({name: 0 for name, *_ in stores})
    consumers.update(consumer for consumer, _, _ in needs)
    owners = Counter(owner for _, _, owner in needs)
    pairs = Counter((consumer, owner) for consumer, _, owner in needs)

    out.append("Needs use the round-one inventory until the crossings scanner supplies the round-two baseline.")
    heading(out, "Architecture", ("Measure", "Count"), [
        ("Converted stores", len(stores)),
        ("Checked-in needs", len(needs)),
        ("Files outside shell, root and stores that name WindowStores", len(windows)),
        ("Owner parameters", counts(ref, "owner-parameter-limits")),
        ("Root call sites outside root", counts(ref, "root-call-site-limits")),
        ("Root public functions", sum(int(public) for _, public, _, _ in roots)),
        ("Root forwarders", sum(int(forwarders) for _, _, _, forwarders in roots)),
        ("Store and root operation edges", len(edges)),
        ("Lateral import pairs", len(lateral)),
        ("View runtime and settings references", counts(ref, "view-runtime-settings-ref-limits")),
        ("Functions taking the whole Ui", counts(ref, "ui-parameter-limits")),
        ("External signal writes", counts(ref, "external-signal-write-limits")),
    ])
    heading(out, "Needs by consumer", ("Consumer", "Needs"), sorted(consumers.items()))
    heading(out, "Needs by owner", ("Owner", "Needs"), sorted(owners.items()))
    directions = {tuple(sorted(pair)) for pair in pairs}
    heading(out, "Needs in both directions", ("A", "B", "A to B", "B to A"), [
        (left, right, pairs[left, right], pairs[right, left] if left != right else "—")
        for left, right in sorted(directions)
    ])
    return out


def scenario_timings(directory):
    """Read the head host lane's existing per-scenario elapsed milliseconds."""
    if not directory.is_dir():
        raise ValueError(f"scenario timings directory does not exist: {directory}")
    return [
        (path.stem, int(path.read_text(encoding="utf-8")))
        for path in sorted(directory.glob("*.txt"))
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--head", help="head revision (default: working tree)")
    comparison = parser.add_mutually_exclusive_group()
    comparison.add_argument("--base", help="base revision to compare with head")
    comparison.add_argument("--merge-base", help="the already resolved merge base")
    parser.add_argument("--base-data", type=Path, help="lists migrated from a merge base that predates the TSV files")
    parser.add_argument("--head-data", type=Path, help="lists migrated from a head that predates the TSV files")
    parser.add_argument("--scenario-timings", type=Path, help="head host lane's app-scenario-timings directory")
    args = parser.parse_args()
    if args.base_data and not (args.base or args.merge_base):
        parser.error("--base-data requires --base or --merge-base")
    if args.head_data and not args.head:
        parser.error("--head-data requires --head")
    try:
        head = revision(args.head) if args.head else None
        parts = render(args.head_data or head, f"Head (`{head[:12]}`)" if head else "Working tree", required=True)
        if args.scenario_timings:
            timings = scenario_timings(args.scenario_timings)
            heading(parts, "Head scenario timings", ("Scenarios", "Sum (seconds)"), [
                (len(timings), f"{sum(ms for _, ms in timings) / 1000:.3f}")
            ])
        base = revision(args.merge_base) if args.merge_base else None
        if args.base:
            base = git("merge-base", head or revision("HEAD"), revision(args.base))
        if base:
            parts.extend(["", *render(args.base_data or base, f"Merge base (`{base[:12]}`)")])
        print("\n".join(parts))
    except (ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"coupling report: {error}\n")


if __name__ == "__main__":
    main()
