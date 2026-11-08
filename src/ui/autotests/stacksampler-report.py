#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Turn the file of StackSampler into a table of functions.

Usage: stacksampler-report.py FILE [FILTER]
The table lists the functions by the number of samples that hold the function in the stack (inclusive), and by the number of
samples whose top frame is the function (self). Samples in which the thread waits for events are not counted. With FILTER, only the
samples that hold a function with this text in its name count.
"""
import collections
import subprocess
import sys

IDLE = ("nanosleep", "epoll_wait", "ppoll", "poll", "g_main_context_poll", "QEventDispatcherGlib::processEvents", "__poll", "pthread_cond_wait")


def main():
    path = sys.argv[1]
    keep = sys.argv[2] if len(sys.argv) > 2 else None
    samples, current = [], []
    for line in open(path):
        line = line.strip()
        if line == "--":
            samples.append(current)
            current = []
        else:
            current.append(line)
    addresses = collections.defaultdict(set)
    for sample in samples:
        for entry in sample:
            module, _, offset = entry.rpartition("+")
            addresses[module].add(offset)
    names = {}
    for module, offsets in addresses.items():
        ordered = sorted(offsets)
        try:
            # The return address is one past the call. Look up the byte before it.
            # A program that is not position independent has absolute addresses in its debug information.
            base = 0x400000 if module.rsplit("/", 1)[-1].startswith("tst_") else 0
            query = [hex(int(o, 16) - 1 + base) for o in ordered]
            out = subprocess.run(["addr2line", "-f", "-C", "-e", module, *query], capture_output=True, text=True).stdout.split("\n")
        except OSError:
            out = []
        for i, offset in enumerate(ordered):
            name = out[2 * i] if 2 * i < len(out) else "?"
            names[(module, offset)] = name if name != "??" else module.rsplit("/", 1)[-1] + "+" + offset
    inclusive, own, total = collections.Counter(), collections.Counter(), 0
    for sample in samples:
        functions = [names[tuple(e.rpartition("+")[::2])] for e in sample]
        # The first frame is the return trampoline of the signal.
        functions = functions[1:]
        if not functions or any(idle in f for f in functions[:8] for idle in IDLE):
            continue
        if keep and not any(keep in f for f in functions):
            continue
        total += 1
        own[functions[0]] += 1
        for function in set(functions):
            inclusive[function] += 1
    print("busy samples:", total, "of", len(samples))
    print("\ninclusive:")
    for function, count in inclusive.most_common(45):
        print("%6d %5.1f%%  %s" % (count, 100.0 * count / max(total, 1), function[:150]))
    print("\nself:")
    for function, count in own.most_common(20):
        print("%6d %5.1f%%  %s" % (count, 100.0 * count / max(total, 1), function[:150]))


main()
