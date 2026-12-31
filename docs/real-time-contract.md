# Real-time decode contract

Status: written 2027-01-01 from a code read. Not measured under an allocator trace yet.

## The contract

The browser adopts `tpt-cadence`'s contract as its media standard (spec §7.15.14):

```text
All allocation at open/init/configure.
decode() allocation-free.
decode() lock-free.
decode() panic-free.
```

Audio decode in the audio callback must meet this. A video decoder that cannot meet it runs in a media worker, not on the render or audio path (spec §7.15.14 rule 2).

## Status by decoder

| Decoder | Allocation-free `decode()` | Lock-free `decode()` | Panic-free `decode()` |
| --- | --- | --- | --- |
| `tpt-kinetix-realtime` (`RealtimeDecoder::decode`) | **fail**: copies slices into fresh `Vec`s, clones the reference frame, builds a new `VideoFrame` on each call | pass for this path: no lock in `decoder.rs` or the helpers it calls directly. Full call tree not checked | **not verified**: indexing and per-block parsing are not proven bounded |
| `tpt-kinetix-av1`, `tpt-kinetix-vp9` | not checked | not checked | not checked |

Other points for the realtime decoder:
- Strict mode returns `NotPixelExact` on every call, so only the non-strict path produces frames. The realtime codec has no external reference oracle yet (see `docs/PERFORMANCE.md`).
- The sequence header is set once and then reused, which is the right place to allocate. The per-call copies are the problem, not the header handling.

## Consequence

The browser cannot claim §7.15.14 for any video decoder. Video decode must run in a media worker until the realtime decoder meets the contract, or until its per-call allocations move to configure time.

## What would change the status

1. `decode()` takes caller-owned output and scratch buffers sized at configure time, and copies nothing per slice.
2. A test wraps `decode()` in a counting global allocator and asserts zero allocations after warm-up.
3. A panic-freedom check: every index in the decode path is bounded by checked lengths, and malformed input returns an error. A fuzz target on `RealtimeDecoder::decode` covers this.
4. A lock check: no `Mutex`, `RwLock` or blocking call in the decode path. Confirm with `rg` over the call tree.

Until (1) and (2) pass, the status stays **fail** for allocation.
