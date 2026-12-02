# Batch source blobs over the local socket

Starting with 0.1.24, the Rust importer can send consecutive file blobs in one request. It flushes
the batch before sending an object that depends on them. Large blobs,
directories, snapshots, deltas and commits use the existing single-object
endpoint. Only the local Unix socket exposes batch writes.

## Request v1

Use `PUT` with `Content-Type: application/octet-stream` and the same scoped
bearer credential used for single-object uploads.

| Path | Permission |
| --- | --- |
| `/v1/source/{tenant}/{repository}/uploads/{upload}/blobs` | `repository.write` for the upload owner |
| `/v1/github/{tenant}/{repository}/uploads/{upload}/blobs` | `host.read` for the assigned GitHub source bridge |

The body starts with the five bytes `54 48 53 42 01` followed by a big-endian
unsigned 16-bit frame count. Each entry is a big-endian unsigned 32-bit length
followed by that many bytes of one canonical TreeHarbor Blob frame. The server
computes each digest from the frame. Digests must be strictly increasing in
byte order. Importers start with at most 32 frames. A successful response may advertise
a larger count for subsequent requests in the same import. Every request is
limited to 2 MiB including its header and lengths. A truncated body, trailing bytes, bad frame or repeated
digest fails before reservation.

This request contains one empty blob. Spaces are for readability.

```text
54 48 53 42 01 00 01 00 00 00 16
74 72 65 65 68 61 72 62 6f 72 00 00 01 01
00 00 00 00 00 00 00 00
```

Success returns `{"version":1,"result":{"objects":[...],"state":"stored"}}`.
The array contains the exact `sha256:...` object IDs in request order. A
server accepting up to 128 frames includes the HTTP response header
`X-TreeHarbor-Max-Batch-Objects: 128`. The client validates the full JSON
receipt before using that count. An absent, repeated or malformed header
keeps the 32-frame limit. Higher advertised limits are capped at
128. Restarting an import starts negotiation again. At most one request from
each importer is in flight at a time.

## Durability and retries

The service reserves the batch against the existing upload budget in one
transaction. It writes each canonical frame to durable local storage and
then checks the current principal, repository epoch, session deadline and
object holds again. It marks all members complete in one transaction.
Ordinary source finalization still registers the complete revision separately.

The local store overlaps file syncs in groups of up to 32 blobs. It syncs
their contents before placement, then syncs the placements before returning a
receipt. Existing objects are verified and preserved on retries.

After an ambiguous response, repeat the import with its saved journal.
Identical objects reuse their original reservations and deadline. A failure
after a storage write may leave reserved, incomplete objects until retry or
cleanup. They confer no membership on their own. The new CLI falls back to
single-frame requests on `404 not_found` from an older server. Other failures
follow the ordinary retry and error rules of the same import session.

## Upload a group of related frames

Since 0.1.42 the local full-pack importer can upload blobs, directories, snapshots, change operations and native commits in one request. It sends full frames to `PUT /v1/source/{tenant}/{repository}/uploads/{upload}/frames`. The caller must own the upload and hold `repository.write`. GitHub bridge uploads and remote agent endpoints keep their existing routes.

The THSF v1 envelope starts with `54 48 53 46 01`, then a big-endian unsigned 16-bit count. Each of the 1–128 entries begins with its big-endian unsigned 32-bit length followed by one complete canonical frame. The entire envelope fits in 2 MiB. A single larger object goes through the individual-object endpoint. This is the complete body for one empty blob:

```text
54 48 53 46 01 00 01 00 00 00 16
74 72 65 65 68 61 72 62 6f 72 00 00 01 01
00 00 00 00 00 00 00 00
```

Frames follow dependency order, children first. Each digest occurs once in a batch. A reference must resolve to the right kind of object either earlier in the request or already stored and enrolled in this upload. The service rejects forward references, missing membership, and more than 65,536 references in one batch. Merely knowing a digest cannot grant access to data.

The service reserves the whole batch against the fixed upload budget. It syncs the canonical frames and placements, rechecks the credential, authority, epoch, session and holds, locks the referenced object generations in digest order, then commits the graph edges and all completed members together. An interruption during storage can leave incomplete reservations. Replaying the same journal verifies any existing bytes and uses the original reservations. The separate finish operation registers the native base after all submissions complete.

The success body has `version: 1` and a `result` containing `state: "stored"` and the exact list of object IDs in request order. The client checks every ID before advancing. Capability discovery is the first actual batch PUT. On a `404 not_found` it sends the unacknowledged suffix with the blob and single-object transport. An ambiguous response or any other failure uses the existing import recovery rules.
