# thrum-link

The socket and the framing between a running Thrum program and the tools that inspect it: one JSON object a
line, over loopback, bounded in both directions. `thrum mcp` listens and the program connects.

A game made with the SDK and an engine scene both speak it, each with its own requests. The cost report
that `frame_costs` answers with is here too, because both fill in the same one. Only a development
build depends on this crate, so a shipped program holds no link.
