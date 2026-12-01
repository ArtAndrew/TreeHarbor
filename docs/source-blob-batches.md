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

After an ambiguous response, repeat the import with its saved journal.
Identical objects reuse their original reservations and deadline. A failure
after a storage write may leave reserved, incomplete objects until retry or
cleanup. They confer no membership on their own. The new CLI falls back to
single-frame requests on `404 not_found` from an older server. Other failures
follow the ordinary retry and error rules of the same import session.

## Dedicated ext4 source volume (experimental)

An operator with a separate Linux ext4 filesystem for TreeHarbor source
objects can start the candidate server with:

```sh
treeharbor serve --config /srv/treeharbor/service.json --dedicated-source-mount /mnt/treeharbor-source
```

Set `storage.root` to a private, direct child of that mount, for example
`/mnt/treeharbor-source/objects`. Use a service-owned 0700 mount and storage
directory, Linux 5.8 or later, and a private read-write `nodev,nosuid` mount.
Reserve the whole filesystem for the service, including across mount namespaces.
The startup check accepts the storage directory and ext4's root-owned `lost+found`.

The service writes up to 128 negotiated temporary objects, flushes the filesystem,
installs their immutable names, then flushes the filesystem again before
publishing any receipt. The on-disk objects use the ordinary storage format.
After a writeback or mount-identity error, source uploads stop on that
running backend. Stop the service and inspect the volume before restarting
and retrying the import with its journal.
