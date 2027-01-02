# AA2 Forward Architecture Contract

Status: **adopted for AA2**. Existing compatibility paths are retained until
the AA3 removal gate. This document does not delete ABI v1, Manifest v1/v2,
Project v1/v2, or their fixtures.

## Standard formats and ownership

- ABI v2 is the only future Plugin execution contract. New Plugin work targets
  it directly; ABI v1 is a legacy compatibility path pending AA3.
- Manifest v3 is the standard Plugin declaration format. Manifest v1/v2 stay
  available only for the current compatibility line until AA3.
- Frame-based Project v3 is the standard Engine Project foundation. Project
  v1/v2 are retained pending AA3.
- M5.1's future Project Model is not developed as another wire format. Useful
  types and numeric contracts may be individually reused after review.
- Music-facing time, Tempo Maps, Beats, Tracks, and Arrangement belong to the
  SDK. The Engine consumes integer Sample Frames and explicit Event/Audio
  Graphs.
- Portable Project v3 parsing and validation belong in `functone-project`
  in principle. Public API stabilization and crate placement are AA4 work; this
  milestone does not preempt that API decision.
- Do not add new public APIs to formats already scheduled for retirement.

## Contracts preserved

AA2 does not change ABI v2 Binary Layout, Host Resource Policy, or the PD2
Manifest v3 / Project v3 static-data contract. In particular, Create Assets
are declared and bounded by Manifest v3, resolved and pinned before Guest
Create, and passed over the existing ABI v2 Asset table. No Project path or
Host file service is exposed to Guest code.

The existing `create_identity_sha256` keeps its established narrow meaning:
Manifest, Module, and sorted Asset content identity. It is not redefined as a
complete Create Invocation Identity or Render Identity. Those broader
identities require a separately specified contract in AA4 or later.

## Compatibility and release line

The PD2c-complete revision is a candidate reproducible snapshot of the old
compatibility environment. A possible release convention is v0.2.0 for the
legacy compatibility line and v0.3.0 for the streamlined line after AA3. This
is only a candidate: no package version, tag, or release is changed by AA2a.
Old environments may be reproduced from a pinned Git revision/release rather
than kept indefinitely on the current main line.

## Stage boundary

AA2a establishes this contract and the first direct ABI v2 polyphonic Sine
Instrument. AA2b migrates `parameter-sine` to a native ABI v2 Instrument and
checks static values, defaults, required/range/domain constraints. AA2c
reviews packaging and ABI v2 Plugin consistency, prepares the removal gate,
and defines concrete AA3 start conditions. No stage here authorizes ABI v1 or
old Project removal before AA3.
