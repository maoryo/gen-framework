# Gen Framework Release Notes

Add the newest version section at the top using this exact header format:

```
## vX.Y.Z
```

The release workflow (`xtask release-gen-framework`) extracts the content under
the matching version header until the next `## v...` header. If no matching
section is found, the release fails. Pass `--without-release-notes` to skip.

<!-- Add new version sections below this line, newest first -->

## v0.5.1

### Highlights

- Added optional release notes support to the release workflow
- Release notes are now read from `gen-framework/RELEASE_NOTES.md` during `xtask release-gen-framework`

### Changes

- **xtask**: New `--include-release-notes` flag (default: `true`) on `release-gen-framework` command
- **xtask**: `extract_release_notes` parses version-specific sections from this file
- **workflow**: New `include_release_notes` checkbox in the GitHub Actions release UI
- **workflow**: Flag value is passed through to `xtask` via `--include-release-notes=<true|false>`

### Notes

- To skip release notes, uncheck `include_release_notes` in the Actions UI or pass `--include-release-notes=false` on CLI
