#!/usr/bin/env python3
"""Extract the existing architecture lists from a round-one checkout."""
import argparse
import ast
import re
from pathlib import Path

# Scanner vocabulary such as ALL_TREES stays beside the scanner.
LISTS = {
    "REMOVED_UI_STRUCTS": "s",
    "SHELL_STATICS": "sss",
    "PLATFORM_CFG_OUTSIDE_HOST": "s",
    "CROSS_SCREEN_IMPORTS": "ss",
    "IMPORT_VALUES_OUTSIDE_HOST": "s",
    "IMPORT_FETCH_EXCEPTIONS": "s",
    "UI_PARAMETER_LIMITS": "sn",
    "OWNER_PARAMETER_LIMITS": "sn",
    "ROOT_CALL_SITE_LIMITS": "sn",
    "KIT_WIRING_SERVICES": "s",
    "CONVERTED_STORE_PUBLIC_FN_EXCEPTIONS": "sn",
    "KNOWN_NEED_OWNERS": "s",
    "CONVERTED_STORE_NEEDS": "sss",
    "ROOT_FILE_LIMITS": "snnn",
    "WINDOW_STORES_OUTSIDE_SHELL_AND_ROOT": "s",
    "CONVERTED_STORES": "stores",
    "STORE_ROOT_OPERATION_EDGES": "ss",
    "EXTERNAL_SIGNAL_WRITE_LIMITS": "sn",
    "VIEW_RUNTIME_SETTINGS_REF_LIMITS": "sn",
}
STRING = r'"(?:[^"\\]|\\.)*"'
SCALAR = re.compile(STRING + r"|\b\d+\b")


def values(text):
    tokens = SCALAR.findall(text)
    rest = SCALAR.sub("", text)
    if rest.strip(" &()\t\n,"):
        raise ValueError(f"unrecognized list content: {rest}")
    return [ast.literal_eval(token) for token in tokens]


def records(name, body, schema):
    if name == "CONVERTED_STORES":
        entries = re.findall(
            r'ConvertedStore\s*\{\s*name:\s*(".*?"),\s*store_files:\s*&\[(.*?)\],'
            r'\s*page_files:\s*&\[(.*?)\],\s*port_files:\s*&\[(.*?)\],\s*\},',
            body, re.S,
        )
        if len(entries) != body.count("ConvertedStore {"):
            raise ValueError("could not decode converted stores")
        return [[ast.literal_eval(store), *((",".join(values(paths)) or "-") for paths in file_sets)]
                for store, *file_sets in entries]
    if name == "SHELL_STATICS":
        entries = []
        note = ""
        for line in body.splitlines():
            entry, _, comment = line.strip().partition("//")
            if entry.strip():
                file, symbol = values(entry)
                entries.append([file, symbol, comment.strip() or note or "-"])
                if comment:
                    note = ""
            elif comment:
                note = comment.strip()
        return entries
    fields = values(re.sub(r"//[^\n]*", "", body))
    if len(fields) % len(schema):
        raise ValueError(f"wrong row width for {name}")
    return [fields[start:start + len(schema)] for start in range(0, len(fields), len(schema))]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--stripped", type=Path, help="write Rust with only the migrated lists removed")
    args = parser.parse_args()
    rust = args.source.read_text()
    args.output.mkdir(parents=True, exist_ok=True)
    for name, schema in LISTS.items():
        definition = re.compile(
            rf"(?m)^(?:///[^\n]*\n)*const {name}: [^\n]+ = &\[(.*?)\];\n", re.S,
        )
        match = definition.search(rust)
        if not match:
            raise ValueError(f"missing list: {name}")
        rows = records(name, match[1], schema)
        data = sorted("\t".join(map(str, row)) for row in rows)
        if len(data) != len(set(data)):
            raise ValueError(f"duplicate row: {name}")
        (args.output / (name.lower().replace("_", "-") + ".tsv")).write_text(
            "\n".join(data) + ("\n" if data else "")
        )
        rust = rust[:match.start()] + rust[match.end():]
    if args.stripped:
        args.stripped.write_text(rust)


if __name__ == "__main__":
    main()
