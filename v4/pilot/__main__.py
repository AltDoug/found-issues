"""Use python3 -I /absolute/path/to/v4/pilot from a trusted checkout."""
from pathlib import Path
import signal
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pilot.job import main

for sig in (signal.SIGHUP, signal.SIGTERM):
    signal.signal(sig, signal.default_int_handler)

raise SystemExit(main(sys.argv[1:]))
