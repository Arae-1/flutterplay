#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare the logs of araeplay-grouptest. Run it with: python3 -I groupsync_analyze.py HOST.log MEMBER.log [MEMBER.log ...]

The log lines are "T <ns> <role> audio-pts <seconds>" and "T <ns> <role> event <text>".
The time is CLOCK_REALTIME in nanoseconds. All machines must share one clock (containers on one machine do).
For each sample of a member, the script interpolates the audio-pts of the host at the same wall time.
The error is member minus host, in ms. A positive value means that the member is ahead.
"""

import argparse
import bisect
import statistics
import sys


def read_log(path):
    pts = []
    events = []
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            parts = line.split(maxsplit=4)
            if len(parts) < 5 or parts[0] != "T":
                continue
            try:
                when = int(parts[1]) / 1e9
            except ValueError:
                continue
            if parts[3] == "audio-pts":
                try:
                    pts.append((when, float(parts[4])))
                except ValueError:
                    continue
            elif parts[3] == "event":
                events.append((when, parts[4].strip()))
    return pts, events


def host_pts_at(host, times, when, max_gap):
    """Interpolate the host pts at a wall time. Return None when the neighbours do not allow it."""
    i = bisect.bisect_left(times, when)
    if i == 0 or i >= len(host):
        return None
    (t0, p0), (t1, p1) = host[i - 1], host[i]
    if t1 - t0 > max_gap:
        return None
    dt, dp = t1 - t0, p1 - p0
    # The neighbours must be on one smooth stretch: it plays (dp is dt) or it stands (dp is 0).
    if abs(dp - dt) > 0.05 and abs(dp) > 0.01:
        return None
    return p0 + dp * (when - t0) / dt if dt > 0 else p0


def percentile(sorted_values, fraction):
    return sorted_values[int((len(sorted_values) - 1) * fraction)]


def settle_index(samples, start, threshold_ms, hold_s):
    """The first index from start where the error stays below the threshold for hold_s seconds."""
    for i in range(start, len(samples)):
        if samples[-1][0] - samples[i][0] < hold_s:
            return None
        held = True
        for when, error in samples[i:]:
            if when - samples[i][0] >= hold_s:
                break
            if abs(error) >= threshold_ms:
                held = False
                break
        if held:
            return i
    return None


def describe(values):
    if not values:
        return "no samples"
    absolute = sorted(abs(v) for v in values)
    return "samples %d, mean %+.2f ms, p95 %.2f ms, max %.2f ms" % (
        len(values), statistics.fmean(values), percentile(absolute, 0.95), absolute[-1])


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("host_log")
    parser.add_argument("member_logs", nargs="+")
    parser.add_argument("--threshold-ms", type=float, default=20.0, help="error that counts as in sync")
    parser.add_argument("--hold", type=float, default=1.0, help="seconds that the error must stay below the threshold")
    args = parser.parse_args()

    host_pts, host_events = read_log(args.host_log)
    if len(host_pts) < 2:
        print("The host log has no audio-pts lines.", file=sys.stderr)
        return 1
    times = [t for t, _ in host_pts]
    max_gap = 3 * statistics.median(b - a for a, b in zip(times, times[1:]))
    actions = [(t, e) for t, e in host_events if e.startswith("action ") or e == "script-start"]

    origin_time = host_events[0][0] if host_events else times[0]
    status = 0
    print("host events:")
    for when, text in host_events:
        print("  %+8.3f s  %s" % (when - origin_time, text))
    for path in args.member_logs:
        pts, events = read_log(path)
        samples = []
        for when, value in pts:
            reference = host_pts_at(host_pts, times, when, max_gap)
            if reference is not None:
                samples.append((when, (value - reference) * 1000.0))
        print("\nmember %s" % path)
        if not samples:
            print("  no samples matched the host log")
            status = 1
            continue
        joined = next((t for t, e in events if e == "joined"), None)
        first = settle_index(samples, 0, args.threshold_ms, args.hold)
        if first is None:
            print("  time to first sync: never (threshold %.0f ms)" % args.threshold_ms)
            status = 1
            first = 0
        else:
            origin = joined if joined is not None else pts[0][0]
            print("  time to first sync: %.2f s after %s" % (samples[first][0] - origin, "join" if joined else "the first sample"))

        # A transient is the time from a host action to the point where the member is in sync again.
        transient = []
        for when, text in actions:
            if text == "script-start" or when < samples[first][0]:
                continue
            start = bisect.bisect_left([t for t, _ in samples], when)
            settled = settle_index(samples, start, args.threshold_ms, args.hold)
            if settled is None:
                print("  resync after %-18s never" % text)
                status = 1
                continue
            lag = samples[settled][0] - when
            transient.append((when, samples[settled][0]))
            print("  resync after %-18s %.2f s" % (text, lag))

        after = samples[first:]
        steady = [e for t, e in after if not any(a <= t <= b for a, b in transient)]
        print("  all after first sync:   " + describe([e for _, e in after]))
        print("  steady (no transients): " + describe(steady))
        print("  member events:")
        for when, text in events:
            if not text.startswith("state "):
                print("    %+8.3f s  %s" % (when - origin_time, text))
    return status


if __name__ == "__main__":
    sys.exit(main())
