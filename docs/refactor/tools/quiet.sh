#!/bin/sh
# quiet.sh <command...>: run a build or test run without taking over the machine.
# One at a time for all worktrees (others wait for the lock), at background priority, which macOS
# keeps on the efficiency cores, with 4 jobs, or 2 while another cargo is building.
if [ -z "$HALO_QUIET" ]; then
    export HALO_QUIET=1
    exec /usr/bin/lockf -k "/tmp/halopdf-build-$(id -u).lock" "$0" "$@"
fi
jobs=4
pgrep -x cargo >/dev/null && jobs=2
export CARGO_BUILD_JOBS=$jobs RUST_TEST_THREADS=$jobs
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
exec /usr/sbin/taskpolicy -b nice -n 10 "$@"
