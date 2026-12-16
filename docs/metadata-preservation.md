# Transfer metadata

Normal copies and duplicates preserve modification/access times and, for local
Linux/macOS transfers, ACLs and extended attributes.  Copies remain owned by the
user creating them, respect destination creation restrictions (including umask),
and do not inherit set-ID/sticky bits or Linux security/trusted xattrs.  Applying
a copied ACL can therefore restrict its mask to the destination mode.

A move that falls back from rename to copy/delete requires local ownership,
permission/special bits, ACLs and extended attributes to be preserved.  If any
required operation or final verification fails, the original is not deleted.
The incomplete destination is removed where possible; cleanup failures are
logged.  Earlier completed items in a batch remain completed.

Metadata is captured before data reads.  The progress preparation scan captures
directory timestamps before listing those directories.  Directory metadata is
applied after its children.  Metadata and directory entries are synced before
a cross-device move deletes its source.  This does not make a whole tree move
atomic across power loss.

Linux ACLs are preserved through their system.posix_acl_access/default xattrs.
macOS uses native copyfile(3) for ACLs and no-follow xattr APIs for extended
attributes, including Finder metadata/resource forks within the metadata size
limits.  No data or recursive copying is delegated to copyfile.

Symbolic-link metadata addresses the link itself; it never applies metadata to
the link's target.  Final-component no-follow calls and an open handle protect
mode updates.  The surrounding path-based transfer engine still does not provide
protection against arbitrary concurrent ancestor-directory replacement.

SFTP preserves ordinary file/directory access and modification times at protocol
precision.  SFTP v3 has no portable extended-attribute/ACL API or no-follow link
SETSTAT: link timestamps are left unchanged, and a cross-device move requiring
complete local metadata is refused.  Copies between local and SFTP do not promise
ACL/xattr or ownership preservation across hosts.  Download-to-open previews skip
this metadata path and retain their existing executable/quarantine restrictions.

Creation/birth time, change time (ctime), filesystem-specific inode flags,
hard-link relationships and sparse allocation are outside this feature's contract.
Destination timestamp precision is limited by its filesystem.  Metadata capture
is not a snapshot of files being modified concurrently.  Unsupported metadata is
reported rather than silently discarded when applying the supported local
attributes; a filesystem lacking xattrs and having no source xattrs needs none.

## Test

```
cargo fmt --all
cargo test --locked --test metadata_preservation_tests
cargo test --locked
```

The tests force the cross-device branch without needing a second mounted disk.
They cover file/directory times (including the preparation scan), binary xattrs,
Linux access/default ACLs, macOS ACLs, ownership and special-mode policy,
no-follow symbolic links, and injected metadata failures retaining originals.
ACL/xattr tests explicitly report skips if the temporary filesystem lacks support.
