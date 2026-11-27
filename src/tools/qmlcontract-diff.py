#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare what QML sees of the types in two builds.

Usage: qmlcontract-diff.py BUILD_A BUILD_B [--no-run]

A build is a CMake build directory (for example "build" and "build-rust"). The tool makes two comparisons.

1. The ".qmltypes" files that qmltyperegistrar writes for the QML module. The tool compares the types, their access, their exports, and
   their members. A type that QML takes from a foreign class has only its name there: the members of such a type are not in the file.
2. The dump of tst_qmlcontract. The test writes one JSON file for each type (registration, properties, signals, methods, enums, roles) to
   "<build>/qmlcontract". This covers the foreign types. The tool runs the test of each build first. --no-run uses the files that are there.

The exit code is 0 when the builds are the same, 1 when they differ, and 2 when a file is missing or the test fails to run.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

# The files of the QML module, relative to the build directory. Other .qmltypes files in a build belong to tests and to the style.
QMLTYPES_DIR = Path("src/ui/qml")
TEST = Path("bin/tst_qmlcontract")
DUMP_DIR = Path("qmlcontract")
# The attributes that change with the layout of the source file and not with the contract.
IGNORED_KEYS = {"file", "lineNumber"}

TOKEN = re.compile(r'\s*(?:(//[^\n]*)|("(?:[^"\\]|\\.)*")|([{}\[\]:,])|([^\s{}\[\]:,"]+))')


def tokenize(text):
    position = 0
    tokens = []
    while position < len(text):
        match = TOKEN.match(text, position)
        if match is None:
            break
        position = match.end()
        comment, string, punctuation, word = match.groups()
        if comment is not None:
            continue
        if string is not None:
            tokens.append(("string", json.loads(string)))
        elif punctuation is not None:
            tokens.append((punctuation, punctuation))
        elif word is not None:
            tokens.append(("word", word))
    return tokens


class Parser:
    """Parse the text of a .qmltypes file into nested dictionaries: {"kind": ..., "attributes": {...}, "children": [...]}."""

    def __init__(self, text):
        self.tokens = tokenize(text)
        self.index = 0

    def peek(self, offset=0):
        i = self.index + offset
        return self.tokens[i] if i < len(self.tokens) else ("end", None)

    def take(self, kind=None):
        token = self.peek()
        if kind is not None and token[0] != kind:
            raise ValueError(f"expected {kind}, found {token}")
        self.index += 1
        return token

    def value(self):
        kind, text = self.take()
        if kind == "[":
            items = []
            while self.peek()[0] != "]":
                items.append(self.value())
                if self.peek()[0] == ",":
                    self.take()
            self.take("]")
            return items
        if kind == "string":
            return text
        if text in ("true", "false"):
            return text == "true"
        return text

    def block(self, kind):
        self.take("{")
        node = {"kind": kind, "attributes": {}, "children": []}
        while self.peek()[0] != "}":
            word = self.take("word")[1]
            if self.peek()[0] == "{":
                node["children"].append(self.block(word))
            else:
                self.take(":")
                node["attributes"][word] = self.value()
        self.take("}")
        return node

    def parse(self):
        # Skip "import ..." lines: a word "import" is followed by a module name and a version.
        while self.peek()[0] == "word" and self.peek()[1] == "import":
            self.take()
            self.take()
            self.take()
        return self.block(self.take("word")[1])


def canonical(node):
    """Turn a parsed block into plain data. The members of a type are in a list that is sorted, so the order in the file does not count."""
    attributes = {k: v for k, v in node["attributes"].items() if k not in IGNORED_KEYS}
    members = sorted(
        json.dumps(canonical(child), sort_keys=True) for child in node["children"]
    )
    return {"kind": node["kind"], "attributes": attributes, "members": members}


def read_qmltypes(path):
    module = Parser(path.read_text()).parse()
    return {child["attributes"].get("name", f"<{child['kind']}>"): canonical(child) for child in module["children"]}


def qmltypes_files(build):
    root = build / QMLTYPES_DIR
    return {str(p.relative_to(root)): p for p in sorted(root.rglob("*.qmltypes"))}


def flatten(value, path=""):
    """Turn JSON into a map from a path to a value. A list of objects with a "name" or a "signature" is indexed by that text."""
    result = {}
    if isinstance(value, dict):
        if not value and path:
            result[path] = {}
        for key, item in value.items():
            result.update(flatten(item, f"{path}/{key}" if path else key))
    elif isinstance(value, list):
        if not value and path:
            result[path] = []
        for position, item in enumerate(value):
            label = str(position)
            if isinstance(item, dict):
                label = item.get("signature") or item.get("name") or label
            result.update(flatten(item, f"{path}[{label}]"))
    else:
        result[path] = value
    return result


def report_maps(title, first, second, lines):
    """Add the differences of two flat maps to "lines". Return the number of differences."""
    count = 0
    for key in sorted(set(first) | set(second)):
        if key not in second:
            lines.append(f"  {title}: only in A: {key} = {first[key]!r}")
        elif key not in first:
            lines.append(f"  {title}: only in B: {key} = {second[key]!r}")
        elif first[key] != second[key]:
            lines.append(f"  {title}: {key}: A = {first[key]!r}, B = {second[key]!r}")
        else:
            continue
        count += 1
    return count


def compare_qmltypes(a, b, lines):
    count = 0
    files_a, files_b = qmltypes_files(a), qmltypes_files(b)
    for name in sorted(set(files_a) | set(files_b)):
        if name not in files_a or name not in files_b:
            lines.append(f"qmltypes {name}: only in {'A' if name in files_a else 'B'}")
            count += 1
            continue
        types_a, types_b = read_qmltypes(files_a[name]), read_qmltypes(files_b[name])
        found = []
        count += report_maps(name, flatten(types_a), flatten(types_b), found)
        lines.extend(found)
    if not files_a and not files_b:
        lines.append("qmltypes: no .qmltypes file in either build")
        count += 1
    return count


def run_test(build):
    test = build / TEST
    if not test.exists():
        sys.exit(f"{test} does not exist. Build the target tst_qmlcontract first.")
    dump = build / DUMP_DIR
    environment = dict(
        os.environ,
        FLUTTERPLAY_CONTRACT_DUMP_DIR=str(dump),
        QT_QPA_PLATFORM="offscreen",
        DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent",
    )
    environment.pop("FLUTTERPLAY_WRITE_CONTRACT", None)
    # The test writes the dump of each type before it compares the type with its file. A failing comparison does not stop the dump.
    result = subprocess.run([str(test)], env=environment, capture_output=True, text=True)
    if not dump.is_dir():
        sys.exit(f"{test} wrote no dump:\n{result.stdout}\n{result.stderr}")
    return result.returncode


# The contract files of the types (the same folder as tst_qmlcontract reads).
CONTRACT_DIR = Path(__file__).resolve().parents[1] / "ui/autotests/contracts"

# The kinds of a member and the list of a contract that holds them.
MEMBER_LISTS = {"property": "properties", "signal": "signals", "method": "methods", "enum": "enums"}


def member_name(item, kind):
    """A property and an enum are named by "name". A signal and a method are named by their signature without the arguments."""
    if kind in ("property", "enum"):
        return item.get("name", "")
    return item.get("signature", "").split("(", 1)[0]


def without_member(contract, kind, name):
    result = dict(contract)
    result[MEMBER_LISTS[kind]] = [item for item in contract.get(MEMBER_LISTS[kind], []) if member_name(item, kind) != name]
    return result


def has_member(contract, kind, name):
    return any(member_name(item, kind) == name for item in contract.get(MEMBER_LISTS[kind], []))


def check_delta(cpp, rust, delta):
    """The rules of checkRustDelta in src/testing/metaobjectdump.h. Returns (problems, cpp without omit, rust without add)."""
    problems = []
    cpp_out, rust_out = dict(cpp), dict(rust)
    for list_name in ("omit", "add"):
        for entry in delta.get(list_name, []):
            kind, name, reason = entry.get("kind", ""), entry.get("name", ""), entry.get("reason", "").strip()
            where = f"{list_name}: {kind} {name}"
            if kind not in MEMBER_LISTS:
                problems.append(f"{where}: unknown kind")
            elif not name:
                problems.append(f"{where}: no name")
            elif not reason:
                problems.append(f"{where}: no reason")
            elif list_name == "omit":
                if not has_member(cpp, kind, name):
                    problems.append(f"{where}: not in the C++ contract (missing from both)")
                elif has_member(rust, kind, name):
                    problems.append(f"{where}: the Rust object has it")
                else:
                    cpp_out = without_member(cpp_out, kind, name)
            else:
                if not has_member(rust, kind, name):
                    problems.append(f"{where}: the Rust object does not have it (missing from both)")
                elif has_member(cpp, kind, name):
                    problems.append(f"{where}: the C++ contract has it")
                else:
                    rust_out = without_member(rust_out, kind, name)
    return problems, cpp_out, rust_out


def compare_dumps(a, b, lines, rust=None):
    """Compare the dumps of two builds. With rust "a" or "b", the dump of that build is the Rust object: its omit and add file applies."""
    dump_a, dump_b = a / DUMP_DIR, b / DUMP_DIR
    for directory in (dump_a, dump_b):
        if not directory.is_dir():
            sys.exit(f"{directory} does not exist. Run without --no-run.")
    names_a = {p.name for p in dump_a.glob("*.json")}
    names_b = {p.name for p in dump_b.glob("*.json")}
    count = 0
    for name in sorted(names_a | names_b):
        if name not in names_a or name not in names_b:
            lines.append(f"dump {name}: only in {'A' if name in names_a else 'B'}")
            count += 1
            continue
        first_dump = json.loads((dump_a / name).read_text())
        second_dump = json.loads((dump_b / name).read_text())
        delta_file = CONTRACT_DIR / name.replace(".json", ".rust-omit.json")
        if rust and delta_file.exists():
            delta = json.loads(delta_file.read_text())
            if rust == "a":
                # The C++ dump is the second one, the Rust dump the first one.
                problems, cpp_part, rust_part = check_delta(second_dump, first_dump, delta)
                first_dump, second_dump = rust_part, cpp_part
            else:
                problems, cpp_part, rust_part = check_delta(first_dump, second_dump, delta)
                first_dump, second_dump = cpp_part, rust_part
            for problem in problems:
                lines.append(f"{name} ({delta_file.name}): {problem}")
                count += 1
        count += report_maps(name, flatten(first_dump), flatten(second_dump), lines)
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("build_a", type=Path)
    parser.add_argument("build_b", type=Path)
    parser.add_argument("--no-run", action="store_true", help="do not run tst_qmlcontract; use the dumps that are there")
    parser.add_argument("--rust", choices=["a", "b"], help="the build whose objects are Rust: its omit and add files apply to its dumps")
    arguments = parser.parse_args()

    lines = []
    count = compare_qmltypes(arguments.build_a, arguments.build_b, lines)
    if not arguments.no_run:
        for build in (arguments.build_a, arguments.build_b):
            run_test(build)
    count += compare_dumps(arguments.build_a, arguments.build_b, lines, arguments.rust)

    print("\n".join(lines))
    print(f"{count} difference(s) between {arguments.build_a} and {arguments.build_b}")
    return 1 if count else 0


if __name__ == "__main__":
    sys.exit(main())
