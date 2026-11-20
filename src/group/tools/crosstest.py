#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Cross test of the group: one role in Rust, the other role in C++.

Run it with: python3 -I crosstest.py DIRECTION --grouptest PATH --fakeserver PATH --rust-grouptest PATH --analyze PATH

DIRECTION is rust-host (Rust host, C++ guest) or cpp-host (C++ host, Rust member).
All processes run on loopback. The C++ tool streams from a local araeplay-fakeserver.
The script starts the host, reads the JOIN line, starts the member, and waits for both.
Then it reads the logs with groupsync_analyze.py. The test passes when both exit codes are 0
and the member stays in step with the host (the analyzer threshold is 20 ms, held for 1 s).
"""

import argparse
import os
import subprocess
import sys
import tempfile

DURATION_S = 14
SCRIPT = ["--seek-at", "6:40", "--pause-at", "9", "--resume-at", "11"]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("direction", choices=["rust-host", "cpp-host"])
    parser.add_argument("--grouptest", required=True, help="the C++ araeplay-grouptest")
    parser.add_argument("--fakeserver", required=True, help="araeplay-fakeserver")
    parser.add_argument("--rust-grouptest", required=True, help="the Rust example grouptest")
    parser.add_argument("--analyze", required=True, help="groupsync_analyze.py")
    parser.add_argument("--work-dir", help="keep the logs in this directory (it must exist)")
    args = parser.parse_args()

    rust_host = args.direction == "rust-host"
    processes = []
    with tempfile.TemporaryDirectory() as temporary:
        work = args.work_dir or temporary
        try:
            server = subprocess.Popen([args.fakeserver, "--stream-seconds", "120"], stdout=subprocess.PIPE,
                                      stderr=subprocess.DEVNULL, text=True)
            processes.append(server)
            url = server.stdout.readline().strip()
            if not url.startswith("http://"):
                print("The fake server gave no address.", file=sys.stderr)
                return 1

            host_log = os.path.join(work, "host.log")
            member_log = os.path.join(work, "member.log")
            host_command = [args.rust_grouptest if rust_host else args.grouptest, "host"]
            member_command = [args.grouptest if rust_host else args.rust_grouptest, "member"]
            if not rust_host:
                host_command += ["--server", url]
            else:
                member_command += ["--server", url]
            host_command += ["--advertise", "127.0.0.1", "--duration", str(DURATION_S), "--log", host_log] + SCRIPT
            member_command += ["--log", member_log]

            host = subprocess.Popen(host_command, stdout=subprocess.PIPE, text=True)
            processes.append(host)
            join = host.stdout.readline().strip()
            print(join)
            if not join.startswith("JOIN key="):
                print("The host printed no JOIN line.", file=sys.stderr)
                return 1
            fields = dict(part.split("=", 1) for part in join.split()[1:])
            member_command += ["--address", fields["address"], "--key", fields["key"]]
            member = subprocess.Popen(member_command)
            processes.append(member)

            codes = {"host": host.wait(timeout=60), "member": member.wait(timeout=60)}
            print("exit codes:", codes)
            if codes["host"] != 0 or codes["member"] != 0:
                return 1
            analysis = subprocess.run([sys.executable, "-I", args.analyze, host_log, member_log])
            return analysis.returncode
        except subprocess.TimeoutExpired:
            print("A process did not end in time.", file=sys.stderr)
            return 1
        finally:
            for process in processes:
                if process.poll() is None:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    sys.exit(main())
