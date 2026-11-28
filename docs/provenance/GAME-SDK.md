# Game SDK provenance

The SDK crowd is authored in this repository from the GAME-SDK design's Example E. It uses
the SDK's public API and includes no imported game code or assets. The hand-written
`crowd-2d` implementation supplies the paired cost baseline and keeps its own retained traces.

The recorded trace in `examples/crowd-sdk/retained/crowd.txt` contains the straight Mac
timeline's fold and checkpoints, plus 40 committed tick digests at the 64-body setting. Capture a
new candidate with `python3 scripts/sim2d_conformance.py record --package crowd-sdk --trace crowd
--output tmp/game-sdk-wp2/crowd-candidate.txt`. The independent target runs compare the full
64- and 10,000-body timelines to those commitments and verify the replay digest for eight ticks.
The Mac merge test compares every digest of the small slice.

The target records and paired release costs are kept in the [WP2 evidence folder][proofs].
The cost runs use an eight-tick history in both games and count allocations in the process,
including the SDK's rule workers.

[Example E](../plans/GAME-SDK/DESIGN.md#e-the-swarm-games-core-loop)

[proofs]: ../../.orchestrate/evidence/GAME-SDK/WP2/
