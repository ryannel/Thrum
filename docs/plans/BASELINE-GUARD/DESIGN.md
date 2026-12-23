# Exact reference images: compared on demand, and changed only on purpose

Some scenes have retained reference images that a fresh draw must equal byte for byte. `.config/exact-baselines.json`
registers each: its owner, its reference files, how a candidate is drawn and compared, and the files that decide the
comparison. [The module list](../ARCHITECTURE.md#exact-baselines) holds the rulings that explain them. How the module
came to be is in Git (`git log -- docs/plans/BASELINE-GUARD/DESIGN.md`).

<a id="scheduling-exact-images-and-motion-wp4"></a>

## Drawing and comparing them

`python3 scripts/exact_baselines.py verify`, or `./dev slow exact-images`, draws every baseline from this checkout's
commit, on the Mac and in Chrome, and compares it with its reference. It holds the GPU and Chrome while it runs and
takes about 16 minutes on a quiet Mac. `motion` draws the native matrices' real-time arms instead, holds every device,
and needs a quiet Mac, because a dropped frame would count against it.

- It refuses a tree with uncommitted changes, and says so by name when the disk is nearly full.
- It cooks the showcase valley fresh and takes every input from the checkout and its own output.
- A difference exits 1 and names the baseline, its owner and the comparison.
- The Chrome captures all serve one bundle that the verifier built. Each page reports the SHA-256 of the Wasm it
  loaded, and a page that loaded another file fails, whatever its pixels.
- Compact records stay under `tmp/baseline-guard/`; the captures of a run that passed are removed.

## The reference guard

`python3 scripts/exact_baselines.py guard`, a step of `./dev check`, draws nothing and takes about a second. A change
that moves an image could otherwise be made to pass by regenerating the reference, loosening the comparison or taking
the baseline out of the registry.

Each baseline holds a **pin**, a SHA-256 over its definition and the Git object IDs of its reference and comparison
files, and a **refresh**, `{"why": "..."}`. The guard compares the commit's registry with the one at the merge base with
main. It fails, naming the baseline and its owner, when a pin does not match the commit, a protected file has an
uncommitted change, a pin changed and its `why` did not, a new baseline has no `why`, or a baseline left the list
without an entry in `retired`.

To refresh one, commit the change to the reference or the comparison, run `guard`, copy the pin it prints, say why in
`refresh`, and commit that. A reviewer then sees each change of a reference in one place, with its reason.
